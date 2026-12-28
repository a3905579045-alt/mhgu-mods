//! Local-only, read-only resource viewer. Never use HTTP parameters as paths.
mod api;
mod catalog;

use anyhow::Result;
use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use catalog::Catalog;
use clap::Parser;
use std::{
    net::Ipv4Addr,
    path::PathBuf,
    process::Command,
    sync::{Arc, RwLock},
};
use tokio::{net::TcpListener, sync::Semaphore};

#[derive(Parser)]
#[command(about = "猎境 · 离线预览 MHGU 模型、动作、贴图与特效")]
struct Options {
    /// 指定 RomFS、目录、ARC 或单个资源，可重复。默认读取 MHGU_ROMFS 和本仓库的插件成品
    #[arg(long, value_name = "PATH")]
    root: Vec<PathBuf>,
    /// 本机端口，0 表示自动分配
    #[arg(long, default_value_t = 7815)]
    port: u16,
    /// 不自动打开浏览器
    #[arg(long)]
    no_open: bool,
    /// 只检查资源索引
    #[arg(long)]
    check: bool,
}

fn open(url: &str) {
    let mut cmd = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        Command::new("explorer")
    } else {
        Command::new("xdg-open")
    };
    if let Err(e) = cmd.arg(url).spawn() {
        eprintln!("请用浏览器打开 {url} ({e})");
    }
}

async fn local_only(req: Request, next: Next) -> Response {
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let local = host
        .parse::<axum::http::uri::Authority>()
        .is_ok_and(|authority| {
            matches!(authority.host(), "127.0.0.1" | "localhost")
                && !authority.as_str().contains('@')
        });
    if !local
        || headers
            .get(header::ORIGIN)
            .is_some_and(|v| v != &format!("http://{host}"))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
        "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'"));
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

// Embed all files in release builds. During development each refresh also
// reloads the same, fixed set of files from this checkout.
macro_rules! web {
    ($name:literal, $mime:literal) => {
        get(|| async {
            let body = include_str!(concat!("../web/", $name));
            #[cfg(debug_assertions)]
            let body = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/web/", $name))
                .unwrap_or_else(|_| body.to_owned());
            ([(header::CONTENT_TYPE, $mime)], body)
        })
    };
}

#[tokio::main]
async fn main() -> Result<()> {
    let opts = Options::parse();
    let catalog = Catalog::scan(&opts.root)?;
    let total: usize = catalog.sources.values().sum();
    println!(
        "猎境 · {} 个来源，{total} 项可浏览资源",
        catalog.sources.len()
    );
    for (source, count) in &catalog.sources {
        println!("  {source}  {count}");
    }
    for warning in catalog.warnings.iter().take(8) {
        eprintln!("  {warning}");
    }
    if total == 0 {
        eprintln!("未找到资源。请设置 MHGU_ROMFS 或用 --root 指定目录。");
    }
    if opts.check {
        anyhow::ensure!(
            total > 0 && catalog.warnings.is_empty(),
            "请检查上面的资源索引"
        );
        return Ok(());
    }
    let lib = Arc::new(api::Library {
        catalog: RwLock::new(Arc::new(catalog)),
        paths: opts.root,
        workers: Semaphore::new(4),
    });
    let app = Router::new()
        .route("/", web!("index.html", "text/html; charset=utf-8"))
        .route("/design.css", web!("design.css", "text/css"))
        .route("/viewer.css", web!("viewer.css", "text/css"))
        .route("/viewer.js", web!("viewer.js", "text/javascript"))
        .route("/render.js", web!("render.js", "text/javascript"))
        .route("/shaders.js", web!("shaders.js", "text/javascript"))
        .route("/scene.js", web!("scene.js", "text/javascript"))
        .route("/timeline.js", web!("timeline.js", "text/javascript"))
        .route("/library.js", web!("library.js", "text/javascript"))
        .route("/pose.js", web!("pose.js", "text/javascript"))
        .route("/effect.js", web!("effect.js", "text/javascript"))
        .route("/api/info", get(api::info))
        .route("/api/assets", get(api::assets))
        .route("/api/data", get(api::data))
        .route("/api/reload", post(api::reload))
        .layer(middleware::from_fn(local_only))
        .with_state(lib);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, opts.port)).await?;
    let url = format!("http://{}/", listener.local_addr()?);
    println!("{url}   Ctrl+C 退出");
    if !opts.no_open {
        open(&url);
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
