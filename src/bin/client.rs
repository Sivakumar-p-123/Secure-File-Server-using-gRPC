use clap::{Parser, Subcommand};
use tonic::Request;
use std::fs;

pub mod pb {
    tonic::include_proto!("fileserver");
}

// ✅ FIXED: NO pb::fileserver
use pb::file_service_client::FileServiceClient;
use pb::{UploadRequest, DownloadRequest};

#[derive(Parser)]
#[command(name = "fileserver-client")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Upload {
        file: String,
    },
    Download {
        unique_id: String,
        password: String,
        path: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let mut client = FileServiceClient::connect("http://127.0.0.1:50051").await?;

    match cli.command {
        Commands::Upload { file } => {
            let data = fs::read(&file)?;

            let request = Request::new(UploadRequest {
                filename: file,
                data,
            });

            let response = client.upload_file(request).await?;
            println!(
                "Upload successful. unique_id = {}",
                response.into_inner().unique_id
            );
        }

        Commands::Download {
            unique_id,
            password,
            path,
        } => {
            let request = Request::new(DownloadRequest { unique_id, password });

            let response = client.download_file(request).await?;
            fs::write(&path, response.into_inner().data)?;
            println!("File downloaded to {}", path);
        }
    }

    Ok(())
}
