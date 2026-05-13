package pipeline

import (
	"context"
	"errors"
	"fmt"
	"sync"

	"github.com/resplix/storefront/go/storage/provider"
)

// BroadcastTarget dictates where to fan-out chunks.
type BroadcastTarget struct {
	Name string
	Sink provider.MultipartSink
	Path string
}

// BroadcastMode configures the failure tolerance of the broadcast pipeline.
type BroadcastMode int

const (
	// CollectAll - Wait for all, report everything
	CollectAll BroadcastMode = iota

	// BestEffort - Success if ANY target succeeds
	BestEffort

	// RequireAll - Fail if ANY target fails
	RequireAll

	// Quorum - Require N successes
	Quorum
)

// BroadcastChunk carries a zero-copy pointer to a chunk's memory slice.
type BroadcastChunk struct {
	PartNumber int32
	Data       []byte
	Checksum   string // Optional
}

// BroadcastEvent is a tagged union of zero-copy chunk distribution messages.
type BroadcastEvent interface {
	IsTerminal() bool
}

type ChunkEvent struct {
	Chunk BroadcastChunk
}

func (e ChunkEvent) IsTerminal() bool { return false }

type FinishEvent struct{}

func (e FinishEvent) IsTerminal() bool { return true }

type AbortEvent struct {
	Reason string
}

func (e AbortEvent) IsTerminal() bool { return true }

type TargetState string

const (
	StateCompleted TargetState = "completed"
	StateFailed    TargetState = "failed"
	StateAborted   TargetState = "aborted"
)

type TargetReport struct {
	Target        BroadcastTarget
	State         TargetState
	Error         error
	PartsUploaded int
}

type BroadcastReport struct {
	TotalTargets      int
	SuccessfulTargets int
	FailedTargets     int
	TargetReports     []TargetReport
	Mode              BroadcastMode
	Quorum            int // Only for Quorum mode
}

func (r *BroadcastReport) Success() bool {
	switch r.Mode {
	case BestEffort:
		return r.SuccessfulTargets > 0
	case RequireAll:
		return r.FailedTargets == 0
	case Quorum:
		return r.SuccessfulTargets >= r.Quorum
	case CollectAll:
		fallthrough
	default:
		return true // Always "succeeds" but check FailedTargets
	}
}

// Broadcast streams chunks concurrently to multiple targets (zero-copy fanout).
func Broadcast(ctx context.Context, targets []BroadcastTarget, mode BroadcastMode, quorum int, events <-chan BroadcastEvent) *BroadcastReport {
	targetChannels := make([]chan BroadcastEvent, len(targets))
	for i := range targets {
		targetChannels[i] = make(chan BroadcastEvent, 8) // Buffered for backpressure
	}

	var wg sync.WaitGroup
	results := make(chan TargetReport, len(targets))

	for i, target := range targets {
		wg.Add(1)
		go runTargetWorker(ctx, target, targetChannels[i], results, &wg)
	}

	go func() {
		for event := range events {
			for _, ch := range targetChannels {
				select {
				case ch <- event:
				case <-ctx.Done():
					return
				}
			}

			if event.IsTerminal() {
				break
			}
		}

		for _, ch := range targetChannels {
			close(ch)
		}
	}()

	wg.Wait()
	close(results)

	reports := make([]TargetReport, 0, len(targets))
	for report := range results {
		reports = append(reports, report)
	}

	return aggregateReport(reports, mode, quorum)
}

func runTargetWorker(ctx context.Context, target BroadcastTarget, events <-chan BroadcastEvent, results chan<- TargetReport, wg *sync.WaitGroup) {
	defer wg.Done()

	uploadID, err := target.Sink.Begin(ctx, target.Path)
	if err != nil {
		results <- TargetReport{Target: target, Error: err, State: StateFailed, PartsUploaded: 0}
		return
	}

	var parts []provider.MultipartPart

	for event := range events {
		switch e := event.(type) {
		case ChunkEvent:
			part, err := target.Sink.UploadPart(ctx, uploadID, e.Chunk.PartNumber, e.Chunk.Data)
			if err != nil {
				target.Sink.Abort(ctx, uploadID)
				results <- TargetReport{Target: target, Error: err, State: StateFailed, PartsUploaded: len(parts)}
				return
			}
			parts = append(parts, *part)

		case FinishEvent:
			err := target.Sink.Commit(ctx, uploadID, parts)
			if err != nil {
				target.Sink.Abort(ctx, uploadID)
				results <- TargetReport{Target: target, Error: err, State: StateFailed, PartsUploaded: len(parts)}
				return
			}
			results <- TargetReport{Target: target, State: StateCompleted, PartsUploaded: len(parts)}
			return

		case AbortEvent:
			target.Sink.Abort(ctx, uploadID)
			results <- TargetReport{Target: target, State: StateAborted, Error: fmt.Errorf(e.Reason), PartsUploaded: len(parts)}
			return
		}
	}

	// Channel closed without terminal event
	target.Sink.Abort(ctx, uploadID)
	results <- TargetReport{Target: target, State: StateAborted, Error: errors.New("stream ended unexpectedly (no FinishEvent received)"), PartsUploaded: len(parts)}
}

func aggregateReport(reports []TargetReport, mode BroadcastMode, quorum int) *BroadcastReport {
	total := len(reports)
	successes := 0
	failures := 0

	for _, tr := range reports {
		if tr.State == StateCompleted && tr.Error == nil {
			successes++
		} else {
			failures++
		}
	}

	return &BroadcastReport{
		TotalTargets:      total,
		SuccessfulTargets: successes,
		FailedTargets:     failures,
		TargetReports:     reports,
		Mode:              mode,
		Quorum:            quorum,
	}
}
