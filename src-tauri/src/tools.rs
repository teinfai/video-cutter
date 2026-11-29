use crate::{lock, strings, App, Result, TempFile};
use flate2::read::MultiGzDecoder;
use reqwest::{redirect::Policy, Client, Response};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager};

struct Distribution {
    ff_arch: &'static str,
    deno_arch: &'static str,
    ff_hash: &'static str,
    probe_hash: &'static str,
    deno_hash: &'static str,
}

fn distribution() -> Result<Distribution> {
    let (ff_arch, deno_arch, ff_hash, probe_hash, deno_hash) =
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => (
                "darwin-arm64",
                "aarch64-apple-darwin",
                "8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa",
                "d986a8ec7b030899fe66a8a288ed809a3543338705a3ce178cfb85869c5d80be",
                "9f0bf660393da2eaff044cdc7444cb08c73f235849b61d224d825a194ce7c98e",
            ),
            ("macos", "x86_64") => (
                "darwin-x64",
                "x86_64-apple-darwin",
                "929b375c1182d956c51f7ac25e0b2b0411fb01f6f407aa15c9758efeb4242106",
                "d4da574d6e2e197bd259b47d69cf262df9e312af24ad960444f6d806d3d4c186",
                "4b2f5edd2639b7470f034238b321d7002d8dfb4726d8558f52c17afac370eb2c",
            ),
            ("windows", "x86_64") => (
                "win32-x64",
                "x86_64-pc-windows-msvc",
                "8883a3dffbd0a16cf4ef95206ea05283f78908dbfb118f73c83f4951dcc06d77",
                "f309e6223ad89d2fe54bccd420a7709b66fd27540674e92309578ed491a43c8d",
                "cba84b26e0df5ae7f74fc66b86a95b866872a86292ebd84fa1e959927edd93bf",
            ),
            _ => return Err("unsupported platform".into()),
        };
    Ok(Distribution {
        ff_arch,
        deno_arch,
        ff_hash,
        probe_hash,
        deno_hash,
    })
}

struct Asset {
    name: &'static str,
    url: String,
    digest: String,
}

async fn fetch(client: &Client, url: &str) -> Result<Response> {
    let response = client
        .get(url)
        .header("Accept-Encoding", "identity")
        .send()
        .await?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!("{url}: {}", response.status()).into());
    }
    Ok(response)
}

const YT_RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases/";

async fn yt_release(client: &Client, release_url: &Mutex<Option<String>>) -> Result<Asset> {
    let name = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp_macos"
    };
    let mut response = fetch(
        client,
        &format!("{YT_RELEASES}latest/download/SHA2-256SUMS"),
    )
    .await?;
    let mut sums = Vec::new();
    while sums.len() < 1 << 20 {
        let Some(chunk) = response.chunk().await? else {
            break;
        };
        sums.extend_from_slice(&chunk[..chunk.len().min((1 << 20) - sums.len())]);
    }
    for line in String::from_utf8_lossy(&sums).lines() {
        let mut fields = line.split_whitespace();
        if let (Some(hash), Some(file), None) = (fields.next(), fields.next(), fields.next()) {
            if file.trim_start_matches('*') == name
                && hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
            {
                let base = lock(release_url)
                    .clone()
                    .unwrap_or_else(|| format!("{YT_RELEASES}latest/download/"));
                return Ok(Asset {
                    name: "yt-dlp",
                    url: base + name,
                    digest: hash.to_ascii_lowercase(),
                });
            }
        }
    }
    Err("missing yt-dlp checksum".into())
}

impl App {
    pub fn bin(&self, name: &str) -> PathBuf {
        self.cache
            .join("bin")
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    pub fn yt_args(&self, args: &[&str]) -> Vec<String> {
        let mut list = vec![
            "--js-runtimes".into(),
            format!("deno:{}", self.bin("deno").display()),
            "--ffmpeg-location".into(),
            self.cache.join("bin").display().to_string(),
        ];
        list.extend(strings(args));
        list
    }

    async fn install_tools(&self) -> Result<()> {
        let d = distribution()?;
        let ff = "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/";
        let deno = "https://github.com/denoland/deno/releases/download/v2.9.8/deno-";
        let assets = [
            Asset {
                name: "yt-dlp",
                url: String::new(),
                digest: String::new(),
            },
            Asset {
                name: "ffmpeg",
                url: format!("{ff}ffmpeg-{}.gz", d.ff_arch),
                digest: d.ff_hash.into(),
            },
            Asset {
                name: "ffprobe",
                url: format!("{ff}ffprobe-{}.gz", d.ff_arch),
                digest: d.probe_hash.into(),
            },
            Asset {
                name: "deno",
                url: format!("{deno}{}.zip", d.deno_arch),
                digest: d.deno_hash.into(),
            },
        ];
        let release_url = Arc::new(Mutex::new(None));
        let redirect_url = release_url.clone();
        let build_client = || {
            let redirect_url = redirect_url.clone();
            Client::builder()
                .timeout(Duration::from_secs(1800))
                .redirect(Policy::custom(move |attempt| {
                    let url = attempt.url().as_str();
                    if url.starts_with(&format!("{YT_RELEASES}download/")) {
                        if let Some(base) = url.strip_suffix("SHA2-256SUMS") {
                            *lock(&redirect_url) = Some(base.to_owned());
                        }
                    }
                    Policy::limited(10).redirect(attempt)
                }))
                .build()
        };
        let mut client = None;
        let mut pending = Vec::new();
        let mut total = Some(0u64);
        for mut item in assets {
            match fs::metadata(self.bin(item.name)) {
                Ok(meta) if meta.is_file() => continue,
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
            let client = match &client {
                Some(existing) => existing,
                None => client.insert(build_client()?),
            };
            if item.name == "yt-dlp" {
                item = yt_release(client, &release_url).await?;
            }
            let response = fetch(client, &item.url).await?;
            total = total
                .zip(response.content_length().filter(|n| *n > 0))
                .and_then(|(a, b)| a.checked_add(b));
            pending.push((item, response));
        }
        let bin = self.cache.join("bin");
        let mut received = 0u64;
        for (item, mut response) in pending {
            let (download, mut file) = TempFile::create(&bin, "download")?;
            let mut hash = Sha256::new();
            while let Some(chunk) = response.chunk().await? {
                file.write_all(&chunk)?;
                hash.update(&chunk);
                received += chunk.len() as u64;
                if let Some(total) = total.filter(|n| *n > 0) {
                    lock(&self.inner).tools.percent =
                        (received.saturating_mul(100) / total).min(100) as u32;
                }
            }
            file.flush()?;
            drop(file);
            let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if digest != item.digest {
                return Err(format!("{} checksum mismatch", item.name).into());
            }
            let dest = self.bin(item.name);
            let temp = if item.url.ends_with(".gz") || item.url.ends_with(".zip") {
                let (unpacked, mut file) = TempFile::create(&bin, "unpack")?;
                unpack_tool(&download.0, &dest, item.url.ends_with(".zip"), &mut file)?;
                file.flush()?;
                unpacked
            } else {
                download
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&temp.0, fs::Permissions::from_mode(0o700))?;
            }
            fs::rename(&temp.0, dest)?;
        }
        Ok(())
    }
}

fn unpack_tool(path: &Path, dest: &Path, zipped: bool, out: &mut File) -> Result<()> {
    let input = File::open(path)?;
    if zipped {
        let mut archive = zip::ZipArchive::new(input)?;
        let mut index = None;
        let name = dest.file_name().ok_or("missing executable name")?;
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if entry.is_file()
                && entry
                    .unix_mode()
                    .is_none_or(|m| matches!(m & 0o170000, 0 | 0o100000))
                && Path::new(entry.name()?.as_ref()).file_name() == Some(name)
            {
                if index.is_some() {
                    return Err(format!("duplicate executable {}", name.to_string_lossy()).into());
                }
                index = Some(i);
            }
        }
        let i = index.ok_or_else(|| format!("missing executable {}", name.to_string_lossy()))?;
        io::copy(&mut archive.by_index(i)?, out)?;
    } else {
        io::copy(&mut MultiGzDecoder::new(input), out)?;
    }
    Ok(())
}

pub fn start_prepare(handle: &AppHandle) {
    let app = handle.state::<App>();
    let mut inner = lock(&app.inner);
    if !inner.closing && inner.prepare.is_none() {
        inner.prepare = Some(tauri::async_runtime::spawn(prepare(handle.clone())));
    }
}

async fn prepare(handle: AppHandle) {
    let app = handle.state::<App>();
    if let Err(err) = app.install_tools().await {
        app.log(err);
        lock(&app.inner).tools.error =
            "Could not get the video tools. Check your internet and reopen Video Cutter.".into();
        return;
    }
    let listing = app.output(
        &app.background,
        "ffmpeg",
        &strings(&["-hide_banner", "-encoders"]),
    );
    let encoder = listing.as_ref().ok().and_then(|list| {
        ["h264_videotoolbox", "libx264"]
            .into_iter()
            .find(|encoder| {
                list.lines()
                    .any(|l| l.split_whitespace().nth(1) == Some(*encoder))
            })
    });
    if let Some(encoder) = encoder {
        {
            let mut inner = lock(&app.inner);
            inner.encoder = encoder;
            inner.tools.ready = true;
            inner.tools.percent = 100;
        }
        let _ = app.run(
            &app.background,
            None,
            "yt-dlp",
            &app.yt_args(&["-U"]),
            |_| Ok(()),
        );
    } else {
        lock(&app.inner).tools.error = "This computer's video tool cannot make H.264 files.".into();
    }
}
