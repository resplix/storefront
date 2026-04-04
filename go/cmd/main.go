package main

import (
	"context"
	"fmt"
	"os"

	"github.com/Mwangi-Derrick/storefront/go/storage"
	"github.com/spf13/cobra"
)

var (
	provider    string
	bucket      string
	accessKey   string
	secretKey   string
	filePath    string
	storagePath string
	outputPath  string
)

func main() {
	var rootCmd = &cobra.Command{Use: "storefront-cli"}

	var uploadCmd = &cobra.Command{
		Use:   "upload",
		Short: "Upload a file to storage",
		Run: func(cmd *cobra.Command, args []string) {
			upload()
		},
	}
	uploadCmd.Flags().StringVarP(&provider, "provider", "p", "", "Storage provider (s3, r2, gcs)")
	uploadCmd.Flags().StringVarP(&bucket, "bucket", "b", "", "Bucket name")
	uploadCmd.Flags().StringVarP(&accessKey, "access-key", "", "", "Access key")
	uploadCmd.Flags().StringVarP(&secretKey, "secret-key", "", "", "Secret key")
	uploadCmd.Flags().StringVarP(&filePath, "file", "f", "", "File to upload")
	uploadCmd.Flags().StringVarP(&storagePath, "path", "t", "", "Storage path")
	uploadCmd.MarkFlagRequired("provider")
	uploadCmd.MarkFlagRequired("bucket")
	uploadCmd.MarkFlagRequired("file")
	uploadCmd.MarkFlagRequired("path")

	var downloadCmd = &cobra.Command{
		Use:   "download",
		Short: "Download a file from storage",
		Run: func(cmd *cobra.Command, args []string) {
			download()
		},
	}
	downloadCmd.Flags().StringVarP(&provider, "provider", "p", "", "Storage provider")
	downloadCmd.Flags().StringVarP(&bucket, "bucket", "b", "", "Bucket name")
	downloadCmd.Flags().StringVarP(&accessKey, "access-key", "", "", "Access key")
	downloadCmd.Flags().StringVarP(&secretKey, "secret-key", "", "", "Secret key")
	downloadCmd.Flags().StringVarP(&storagePath, "path", "t", "", "Storage path")
	downloadCmd.Flags().StringVarP(&outputPath, "output", "o", "", "Output file")
	downloadCmd.MarkFlagRequired("provider")
	downloadCmd.MarkFlagRequired("bucket")
	downloadCmd.MarkFlagRequired("path")
	downloadCmd.MarkFlagRequired("output")

	rootCmd.AddCommand(uploadCmd)
	rootCmd.AddCommand(downloadCmd)

	if err := rootCmd.Execute(); err != nil {
		fmt.Println(err)
		os.Exit(1)
	}
}

func upload() {
	config := &storage.Config{
		Provider: storage.Provider(provider),
		Bucket:   bucket,
		Credentials: map[string]interface{}{
			"access_key_id":     accessKey,
			"secret_access_key": secretKey,
		},
	}

	client, err := storage.NewClient(context.Background(), config)
	if err != nil {
		fmt.Printf("Error creating client: %v\n", err)
		os.Exit(1)
	}

	file, err := os.Open(filePath)
	if err != nil {
		fmt.Printf("Error opening file: %v\n", err)
		os.Exit(1)
	}
	defer file.Close()

	_, err = client.Upload(context.Background(), storagePath, file)
	if err != nil {
		fmt.Printf("Error uploading: %v\n", err)
		os.Exit(1)
	}

	fmt.Println("Upload successful")
}

func download() {
	config := &storage.Config{
		Provider: storage.Provider(provider),
		Bucket:   bucket,
		Credentials: map[string]interface{}{
			"access_key_id":     accessKey,
			"secret_access_key": secretKey,
		},
	}

	client, err := storage.NewClient(context.Background(), config)
	if err != nil {
		fmt.Printf("Error creating client: %v\n", err)
		os.Exit(1)
	}

	data, err := client.Download(context.Background(), storagePath)
	if err != nil {
		fmt.Printf("Error downloading: %v\n", err)
		os.Exit(1)
	}

	err = os.WriteFile(outputPath, data, 0644)
	if err != nil {
		fmt.Printf("Error writing file: %v\n", err)
		os.Exit(1)
	}

	fmt.Println("Download successful")
}
