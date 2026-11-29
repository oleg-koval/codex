//! Rasterize one page at a time so large PDFs do not fill the image cache.

use std::io::Write;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use color_eyre::eyre::OptionExt;
use color_eyre::eyre::Result;
use color_eyre::eyre::WrapErr;
use tempfile::NamedTempFile;
use tokio::process::Command;

use crate::sidebar_image::SidebarImage;

#[derive(Debug)]
pub(crate) struct PdfPage {
    pub(crate) image: SidebarImage,
    source: Arc<NamedTempFile>,
    number: u32,
    count: u32,
}

impl PdfPage {
    pub(crate) async fn open(bytes: Vec<u8>) -> Result<Self> {
        const MAX_BYTES: usize = 32 * 1024 * 1024;
        color_eyre::eyre::ensure!(bytes.len() <= MAX_BYTES, "PDF preview limit is 32 MiB");
        let file = tokio::task::spawn_blocking(move || -> Result<_> {
            let mut file = NamedTempFile::new()?;
            file.write_all(&bytes)?;
            Ok(Arc::new(file))
        })
        .await??;
        let info = poppler(Command::new("pdfinfo").arg(file.path())).await?;
        let count = String::from_utf8_lossy(&info)
            .lines()
            .find_map(|line| line.strip_prefix("Pages:"))
            .and_then(|count| count.trim().parse::<u32>().ok())
            .filter(|count| *count > 0)
            .ok_or_eyre("PDF has no readable pages")?;
        Self::render(file, 1, count).await
    }

    pub(crate) fn adjacent(
        &self,
        forward: bool,
    ) -> Option<impl Future<Output = Result<Self>> + use<>> {
        let number = if forward {
            self.number.checked_add(1).filter(|n| *n <= self.count)
        } else {
            self.number.checked_sub(1).filter(|n| *n > 0)
        }?;
        Some(Self::render(Arc::clone(&self.source), number, self.count))
    }

    async fn render(source: Arc<NamedTempFile>, number: u32, count: u32) -> Result<Self> {
        let page = number.to_string();
        let png = poppler(
            Command::new("pdftoppm")
                .args(["-png", "-singlefile", "-scale-to", "1200", "-f"])
                .arg(&page)
                .arg("-l")
                .arg(&page)
                .arg(source.path()),
        )
        .await?;
        let mut image = tokio::task::spawn_blocking(move || SidebarImage::decode(&png)).await??;
        image.set_label(format!("PDF · page {number}/{count}"));
        Ok(Self {
            image,
            source,
            number,
            count,
        })
    }

    pub(crate) fn has_multiple_pages(&self) -> bool {
        self.count > 1
    }
}

async fn poppler(command: &mut Command) -> Result<Vec<u8>> {
    let output = tokio::time::timeout(
        Duration::from_secs(10),
        command
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .wrap_err("PDF preview timed out")?
    .wrap_err("Could not start the PDF renderer. Install Poppler (pdfinfo and pdftoppm)")?;
    color_eyre::eyre::ensure!(
        output.status.success(),
        "Could not render this PDF. It may be damaged or password-protected"
    );
    Ok(output.stdout)
}
