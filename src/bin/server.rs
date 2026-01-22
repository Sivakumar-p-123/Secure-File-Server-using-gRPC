use tonic::{transport::Server, Request, Response, Status};
use sha2::{Digest, Sha256};
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;
use std::sync::Arc;
use tokio::sync::Mutex;

pub mod pb {
    tonic::include_proto!("fileserver"); // matches proto package "fileserver"
}

// ✅ Correct imports — no `pb::fileserver`
use pb::file_service_server::{FileService, FileServiceServer};
use pb::{UploadRequest, UploadResponse, DownloadRequest, DownloadResponse};

#[derive(Clone)]
pub struct MyFileServer {
    conn: Arc<Mutex<Connection>>,
}

impl MyFileServer {
    pub fn new() -> Self {
        let conn = Connection::open("files.db").expect("Failed to open database");

        conn.execute(
            "CREATE TABLE IF NOT EXISTS files (
                unique_id TEXT PRIMARY KEY,
                password_hash TEXT NOT NULL
            )",
            [],
        )
        .expect("Failed to create table");

        Self {
            conn: Arc::new(Mutex::new(conn)),
        }
    }

    fn hash_password(unique_id: &str, password: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(unique_id.as_bytes());
        hasher.update(password.as_bytes());
        format!("{:x}", hasher.finalize())
    }
}

#[tonic::async_trait]
impl FileService for MyFileServer {
    async fn upload_file(
        &self,
        request: Request<UploadRequest>,
    ) -> Result<Response<UploadResponse>, Status> {
        let req = request.into_inner();
        let filename = req.filename;
        let data = req.data;

        let unique_id =
            MyFileServer::hash_password(&filename, &String::from_utf8_lossy(&data));

        let password = "mypassword";
        let password_hash = MyFileServer::hash_password(&unique_id, password);

        let conn = self.conn.clone();
        let unique_id_clone = unique_id.clone();

        tokio::task::spawn_blocking(move || -> Result<(), Status> {
            let conn = conn.blocking_lock();

            conn.execute(
                "INSERT OR REPLACE INTO files (unique_id, password_hash) VALUES (?1, ?2)",
                params![unique_id_clone, password_hash],
            )
            .map_err(|e| Status::internal(e.to_string()))?;

            fs::create_dir_all("files").map_err(|e| Status::internal(e.to_string()))?;
            fs::write(format!("files/{}", unique_id_clone), data)
                .map_err(|e| Status::internal(e.to_string()))?;

            Ok(())
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))??;

        Ok(Response::new(UploadResponse { unique_id }))
    }

    async fn download_file(
        &self,
        request: Request<DownloadRequest>,
    ) -> Result<Response<DownloadResponse>, Status> {
        let req = request.into_inner();
        let unique_id = req.unique_id;
        let password = req.password;

        let conn = self.conn.clone();

        let data = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, Status> {
            let conn = conn.blocking_lock();

            let stored_hash: String = conn
                .query_row(
                    "SELECT password_hash FROM files WHERE unique_id=?1",
                    params![unique_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| Status::internal(e.to_string()))?
                .ok_or(Status::not_found("File not found"))?;

            let password_hash = MyFileServer::hash_password(&unique_id, &password);

            if stored_hash != password_hash {
                return Err(Status::permission_denied("Invalid password"));
            }

            fs::read(format!("files/{}", unique_id))
                .map_err(|e| Status::internal(e.to_string()))
        })
        .await
        .map_err(|e| Status::internal(e.to_string()))??;

        Ok(Response::new(DownloadResponse { data }))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = "127.0.0.1:50051".parse()?;
    println!("📡 FileServer running on {}", addr);

    Server::builder()
        .add_service(FileServiceServer::new(MyFileServer::new()))
        .serve(addr)
        .await?;

    Ok(())
}
