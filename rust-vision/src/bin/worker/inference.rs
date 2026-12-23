use anyhow::Result;
use mcoc_vision::{
    config::{ModelPaths, Models},
    pipeline::{Matrix, MatrixPrediction},
};
use tokio::sync::mpsc::{Receiver, Sender};
use tracing::info;

use crate::job::{InferenceRequest, ResultsRequest};

/// Loads the models once, then runs every request until all senders are dropped.
pub fn serve(
    models: &ModelPaths,
    mut rx_inference: Receiver<InferenceRequest>,
    tx_results: &Sender<ResultsRequest>,
) -> Result<()> {
    let Models {
        gallery,
        area: mut yolo_area,
        digits: mut yolo_digits,
    } = models.load()?;
    while let Some((job, image)) = rx_inference.blocking_recv() {
        info!(job_id = job.vision_job.job_id, "inference started");
        let to_send = Matrix::new(&image, &mut yolo_area, &mut yolo_digits, &gallery)
            .map(|matrix| MatrixPrediction::from(&matrix));
        info!(job_id = job.vision_job.job_id, "inference finished");
        if tx_results.blocking_send((job, to_send)).is_err() {
            break;
        }
    }
    Ok(())
}
