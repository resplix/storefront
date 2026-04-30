package main

import (
	"context"
	"fmt"
	"os"
     "io"
	"log"
	"github.com/Resplix/storefront/go/storage"
	"github.com/spf13/cobra"
)

var (
	provider    string
	bucket      string
	accessKey   string
	secretKey   string
	accountID   string
	accountName string
	connectionString string
	endpoint    string
	region      string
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
	uploadCmd.Flags().StringVarP(&provider, "provider", "p", "", "Storage provider (s3, azure, r2, gcs, digitalocean_spaces, wasabi, minio, backblaze_b2, local, google_drive, dropbox, onedrive)")
	uploadCmd.Flags().StringVarP(&bucket, "bucket", "b", "", "Bucket name")
	uploadCmd.Flags().StringVarP(&accessKey, "access-key", "", "", "Access key")
	uploadCmd.Flags().StringVarP(&secretKey, "secret-key", "", "", "Secret key")
	uploadCmd.Flags().StringVarP(&accountID, "account-id", "", "", "Account identifier for R2")
	uploadCmd.Flags().StringVarP(&accountName, "account-name", "", "", "Account name for Azure Blob")
	uploadCmd.Flags().StringVarP(&connectionString, "connection-string", "", "", "Connection string for Azure Blob")
	uploadCmd.Flags().StringVarP(&endpoint, "endpoint", "", "", "Custom endpoint for S3-compatible providers")
	uploadCmd.Flags().StringVarP(&region, "region", "", "", "Provider region")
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
	downloadCmd.Flags().StringVarP(&accountID, "account-id", "", "", "Account identifier for R2")
	downloadCmd.Flags().StringVarP(&accountName, "account-name", "", "", "Account name for Azure Blob")
	downloadCmd.Flags().StringVarP(&connectionString, "connection-string", "", "", "Connection string for Azure Blob")
	downloadCmd.Flags().StringVarP(&endpoint, "endpoint", "", "", "Custom endpoint for S3-compatible providers")
	downloadCmd.Flags().StringVarP(&region, "region", "", "", "Provider region")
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
			"access_key": accessKey,
			"secret_key": secretKey,
			"account_id": accountID,
			"account_name": accountName,
			"connection_string": connectionString,
		},
		Endpoint: endpoint,
		Region:   region,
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
			"access_key": accessKey,
			"secret_key": secretKey,
			"account_id": accountID,
			"account_name": accountName,
			"connection_string": connectionString,
		},
		Endpoint: endpoint,
		Region:   region,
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
	f, err := os.Create(outputPath)
	if err != nil {
		log.Fatal(err)
	}
	defer f.Close()

    pr, pw := io.Pipe()
	go func() {
		defer pw.Close()
		_, err := io.Copy(pw, data)
		if err != nil {
			fmt.Printf("Error copying data: %v\n", err)
			os.Exit(1)
		}
	}()

	_,err = io.Copy(f, pr)
	if err != nil {
		fmt.Printf("Error writing file: %v\n", err)
		os.Exit(1)
	}

	fmt.Println("Download successful")
}
