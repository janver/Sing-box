use anyhow::{anyhow, Context, Result};
use axum::{
    extract::State,
    http::{HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use rand::Rng;
use regex::Regex;
use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    env,
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    time::Duration,
};
use tokio::{net::TcpListener, sync::RwLock, time::sleep};

const DEFAULT_PRIVATE_KEY: &str = "-----BEGIN EC PARAMETERS-----\nBggqhkjOPQMBBw==\n-----END EC PARAMETERS-----\n-----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIM4792SEtPqIt1ywqTd/0bYidBqpYV/++siNnfBYsdUYoAoGCCqGSM49\nAwEHoUQDQgAE1kHafPj07rJG+HboH2ekAI4r+e6TL38GWASANnngZreoQDF16ARa\n/TsyLyFoPkhLxSbehH/NBEjHtSZGaDhMqQ==\n-----END EC PRIVATE KEY-----\n";
const DEFAULT_CERT: &str = "-----BEGIN CERTIFICATE-----\nMIIBejCCASGgAwIBAgIUfWeQL3556PNJLp/veCFxGNj9crkwCgYIKoZIzj0EAwIw\nEzERMA8GA1UEAwwIYmluZy5jb20wHhcNMjUwOTE4MTgyMDIyWhcNMzUwOTE2MTgy\nMDIyWjATMREwDwYDVQQDDAhiaW5nLmNvbTBZMBMGByqGSM49AgEGCCqGSM49AwEH\nA0IABNZB2nz49O6yRvh26B9npACOK/nuky9/BlgEgDZ54Ga3qEAxdegEWv07Mi8h\naD5IS8Um3oR/zQRIx7UmRmg4TKmjUzBRMB0GA1UdDgQWBBTV1cFID7UISE7PLTBR\nBfGbgkrMNzAfBgNVHSMEGDAWgBTV1cFID7UISE7PLTBRBfGbgkrMNzAPBgNVHRMB\nAf8EBTADAQH/MAoGCCqGSM49BAMCA0cAMEQCIAIDAJvg0vd/ytrQVvEcSm6XTlB+\neQ6OFb9LbLYL9f+sAiAffoMbi4y/0YUSlTtz7as9S8/lciBF5VCUoVIKS+vX2g==\n-----END CERTIFICATE-----\n";

#[derive(Clone, Debug)]
struct AppConfig {
    upload_url: String,
    project_url: String,
    auto_access: bool,
    yt_warpout: bool,
    file_path: PathBuf,
    sub_path: String,
    uuid: String,
    nezha_server: String,
    nezha_port: String,
    nezha_key: String,
    argo_domain: String,
    argo_auth: String,
    argo_port: u16,
    s5_port: Option<u16>,
    tuic_port: Option<u16>,
    hy2_port: Option<u16>,
    anytls_port: Option<u16>,
    reality_port: Option<u16>,
    anyreality_port: Option<u16>,
    cfip: String,
    cfport: u16,
    port: u16,
    name: String,
    chat_id: String,
    bot_token: String,
    disable_argo: bool,
    npm_name: String,
    web_name: String,
    bot_name: String,
    php_name: String,
}

#[derive(Clone, Debug)]
struct RuntimePaths {
    npm_path: PathBuf,
    web_path: PathBuf,
    bot_path: PathBuf,
    php_path: PathBuf,
    sub_path: PathBuf,
    list_path: PathBuf,
    boot_log_path: PathBuf,
    config_path: PathBuf,
    key_file_path: PathBuf,
    private_key_path: PathBuf,
    cert_path: PathBuf,
    tunnel_json_path: PathBuf,
    tunnel_yml_path: PathBuf,
    nezha_config_path: PathBuf,
}

#[derive(Clone, Debug, Default)]
struct AppData {
    sub_base64: String,
}

#[derive(Clone)]
struct HttpState {
    data: Arc<RwLock<AppData>>,
    root_html_path: PathBuf,
}

#[derive(Debug, Serialize)]
struct DeleteNodesPayload {
    nodes: Vec<String>,
}

fn parse_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "1" | "yes" | "on"
    )
}

fn parse_optional_port(name: &str) -> Option<u16> {
    let raw = env::var(name).unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u16>().ok().filter(|port| *port > 0)
}

fn env_string(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_string())
}

fn env_u16(name: &str, default: u16) -> u16 {
    env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u16>().ok())
        .filter(|port| *port > 0)
        .unwrap_or(default)
}

fn random_name() -> String {
    let mut rng = rand::thread_rng();
    (0..6)
        .map(|_| (b'a' + (rng.gen_range(0..26) as u8)) as char)
        .collect()
}

fn config_from_env() -> AppConfig {
    AppConfig {
        upload_url: env_string("UPLOAD_URL", ""),
        project_url: env_string("PROJECT_URL", ""),
        auto_access: parse_bool(&env_string("AUTO_ACCESS", "false")),
        yt_warpout: parse_bool(&env_string("YT_WARPOUT", "false")),
        file_path: PathBuf::from(env_string("FILE_PATH", ".npm")),
        sub_path: env_string("SUB_PATH", "sub"),
        uuid: env_string("UUID", "0a6568ff-ea3c-4271-9020-450560e10d63"),
        nezha_server: env_string("NEZHA_SERVER", ""),
        nezha_port: env_string("NEZHA_PORT", ""),
        nezha_key: env_string("NEZHA_KEY", ""),
        argo_domain: env_string("ARGO_DOMAIN", ""),
        argo_auth: env_string("ARGO_AUTH", ""),
        argo_port: env_u16("ARGO_PORT", 8001),
        s5_port: parse_optional_port("S5_PORT"),
        tuic_port: parse_optional_port("TUIC_PORT"),
        hy2_port: parse_optional_port("HY2_PORT"),
        anytls_port: parse_optional_port("ANYTLS_PORT"),
        reality_port: parse_optional_port("REALITY_PORT"),
        anyreality_port: parse_optional_port("ANYREALITY_PORT"),
        cfip: env_string("CFIP", "saas.sin.fan"),
        cfport: env_u16("CFPORT", 443),
        port: env_u16("PORT", 3000),
        name: env_string("NAME", ""),
        chat_id: env_string("CHAT_ID", ""),
        bot_token: env_string("BOT_TOKEN", ""),
        disable_argo: parse_bool(&env_string("DISABLE_ARGO", "false")),
        npm_name: random_name(),
        web_name: random_name(),
        bot_name: random_name(),
        php_name: random_name(),
    }
}

fn runtime_paths(config: &AppConfig) -> RuntimePaths {
    RuntimePaths {
        npm_path: config.file_path.join(&config.npm_name),
        web_path: config.file_path.join(&config.web_name),
        bot_path: config.file_path.join(&config.bot_name),
        php_path: config.file_path.join(&config.php_name),
        sub_path: config.file_path.join("sub.txt"),
        list_path: config.file_path.join("list.txt"),
        boot_log_path: config.file_path.join("boot.log"),
        config_path: config.file_path.join("config.json"),
        key_file_path: config.file_path.join("key.txt"),
        private_key_path: config.file_path.join("private.key"),
        cert_path: config.file_path.join("cert.pem"),
        tunnel_json_path: config.file_path.join("tunnel.json"),
        tunnel_yml_path: config.file_path.join("tunnel.yml"),
        nezha_config_path: config.file_path.join("config.yaml"),
    }
}

fn create_running_dir(path: &Path) -> Result<()> {
    if path.exists() {
        println!("{} already exists", path.display());
    } else {
        fs::create_dir_all(path).with_context(|| format!("创建目录失败: {}", path.display()))?;
        println!("{} is created", path.display());
    }
    Ok(())
}

fn remove_path_if_exists(path: &Path) {
    if !path.exists() {
        return;
    }

    let result = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };

    if let Err(error) = result {
        eprintln!("删除 {} 失败: {}", path.display(), error);
    }
}

fn should_upload_node(line: &str) -> bool {
    ["vless://", "vmess://", "trojan://", "hysteria2://", "tuic://"]
        .iter()
        .any(|protocol| line.contains(protocol))
}

async fn delete_nodes(client: &Client, config: &AppConfig, paths: &RuntimePaths) {
    if config.upload_url.is_empty() || !paths.sub_path.exists() {
        return;
    }

    let file_content = match fs::read_to_string(&paths.sub_path) {
        Ok(content) => content,
        Err(_) => return,
    };

    let decoded = match BASE64.decode(file_content.trim()) {
        Ok(value) => String::from_utf8_lossy(&value).to_string(),
        Err(_) => return,
    };

    let nodes: Vec<String> = decoded
        .lines()
        .filter(|line| should_upload_node(line))
        .map(ToString::to_string)
        .collect();

    if nodes.is_empty() {
        return;
    }

    let _ = client
        .post(format!("{}/api/delete-nodes", config.upload_url))
        .json(&DeleteNodesPayload { nodes })
        .send()
        .await;
}

fn cleanup_old_files(paths: &RuntimePaths) {
    for path in [
        &paths.web_path,
        &paths.bot_path,
        &paths.npm_path,
        &paths.php_path,
        &paths.boot_log_path,
        &paths.list_path,
        &paths.config_path,
    ] {
        remove_path_if_exists(path);
    }
}

fn get_system_architecture() -> &'static str {
    match env::consts::ARCH {
        "arm" | "aarch64" => "arm",
        _ => "amd",
    }
}

fn get_files_for_architecture(config: &AppConfig) -> Vec<(String, String)> {
    let arch = get_system_architecture();
    let mut files = if arch == "arm" {
        vec![
            (config.web_name.clone(), "https://arm64.ssss.nyc.mn/sb".to_string()),
            (config.bot_name.clone(), "https://arm64.ssss.nyc.mn/bot".to_string()),
        ]
    } else {
        vec![
            (config.web_name.clone(), "https://amd64.ssss.nyc.mn/sb".to_string()),
            (config.bot_name.clone(), "https://amd64.ssss.nyc.mn/bot".to_string()),
        ]
    };

    if !config.nezha_server.is_empty() && !config.nezha_key.is_empty() {
        if !config.nezha_port.is_empty() {
            let agent_url = if arch == "arm" {
                "https://arm64.ssss.nyc.mn/agent"
            } else {
                "https://amd64.ssss.nyc.mn/agent"
            };
            files.insert(0, (config.npm_name.clone(), agent_url.to_string()));
        } else {
            let v1_url = if arch == "arm" {
                "https://arm64.ssss.nyc.mn/v1"
            } else {
                "https://amd64.ssss.nyc.mn/v1"
            };
            files.insert(0, (config.php_name.clone(), v1_url.to_string()));
        }
    }

    files
}

async fn download_file(client: &Client, path: &Path, url: &str) -> Result<()> {
    let response = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("请求下载失败: {}", url))?
        .error_for_status()
        .with_context(|| format!("下载返回非 2xx: {}", url))?;

    let bytes = response.bytes().await.context("读取下载内容失败")?;
    fs::write(path, &bytes).with_context(|| format!("写入文件失败: {}", path.display()))?;
    println!("Download {} successfully", path.display());
    Ok(())
}

fn set_executable(path: &Path) {
    if !path.exists() {
        return;
    }
    match fs::metadata(path) {
        Ok(metadata) => {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o775);
            if let Err(error) = fs::set_permissions(path, permissions) {
                eprintln!("Empowerment failed for {}: {}", path.display(), error);
            } else {
                println!("Empowerment success for {}: 775", path.display());
            }
        }
        Err(error) => eprintln!("读取权限失败 {}: {}", path.display(), error),
    }
}

fn write_argo_config(config: &AppConfig, paths: &RuntimePaths) -> Result<()> {
    if config.disable_argo {
        println!("DISABLE_ARGO is set to true, disable argo tunnel");
        return Ok(());
    }

    if config.argo_auth.is_empty() || config.argo_domain.is_empty() {
        println!("ARGO_DOMAIN or ARGO_AUTH variable is empty, use quick tunnels");
        return Ok(());
    }

    if config.argo_auth.contains("TunnelSecret") {
        fs::write(&paths.tunnel_json_path, &config.argo_auth)?;
        let tunnel_id = config
            .argo_auth
            .split('"')
            .nth(11)
            .unwrap_or_default()
            .to_string();
        let tunnel_yml = format!(
            "tunnel: {}\ncredentials-file: {}\nprotocol: http2\n\ningress:\n  - hostname: {}\n    service: http://localhost:{}\n    originRequest:\n      noTLSVerify: true\n  - service: http_status:404\n",
            tunnel_id,
            paths.tunnel_json_path.display(),
            config.argo_domain,
            config.argo_port
        );
        fs::write(&paths.tunnel_yml_path, tunnel_yml)?;
    } else {
        println!("ARGO_AUTH mismatch TunnelSecret,use token connect to tunnel");
    }

    Ok(())
}

fn command_exists(name: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {} >/dev/null 2>&1", name))
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn run_capture(command: &str) -> Result<String> {
    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .output()
        .with_context(|| format!("执行命令失败: {}", command))?;
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Ok(if stdout.trim().is_empty() { stderr } else { stdout })
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        Err(anyhow!("{}{}", stdout, stderr))
    }
}

fn spawn_background(command: &str) -> Result<()> {
    Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("启动后台进程失败: {}", command))?;
    Ok(())
}

fn extract_keypair(content: &str) -> Option<(String, String)> {
    let private_key = Regex::new(r"PrivateKey:\s*(.+)").ok()?.captures(content)?.get(1)?.as_str().trim().to_string();
    let public_key = Regex::new(r"PublicKey:\s*(.+)").ok()?.captures(content)?.get(1)?.as_str().trim().to_string();
    if private_key.is_empty() || public_key.is_empty() {
        None
    } else {
        Some((private_key, public_key))
    }
}

fn load_or_generate_keypair(paths: &RuntimePaths) -> Result<(String, String)> {
    if paths.key_file_path.exists() {
        let content = fs::read_to_string(&paths.key_file_path)?;
        if let Some((private_key, public_key)) = extract_keypair(&content) {
            println!("Private Key: {}", private_key);
            println!("Public Key: {}", public_key);
            return Ok((private_key, public_key));
        }
        return Err(anyhow!("Failed to extract privateKey or publicKey from key.txt."));
    }

    let output = run_capture(&format!(
        "\"{}\" generate reality-keypair",
        paths.web_path.display()
    ))?;

    let (private_key, public_key) = extract_keypair(&output).ok_or_else(|| anyhow!("Failed to extract privateKey or publicKey from output."))?;
    let content = format!("PrivateKey: {}\nPublicKey: {}\n", private_key, public_key);
    fs::write(&paths.key_file_path, content)?;
    println!("Private Key: {}", private_key);
    println!("Public Key: {}", public_key);
    Ok((private_key, public_key))
}

fn ensure_certificate(paths: &RuntimePaths) -> Result<()> {
    if command_exists("openssl") {
        let private_command = format!(
            "openssl ecparam -genkey -name prime256v1 -out \"{}\"",
            paths.private_key_path.display()
        );
        run_capture(&private_command)?;

        let cert_command = format!(
            "openssl req -new -x509 -days 3650 -key \"{}\" -out \"{}\" -subj \"/CN=bing.com\"",
            paths.private_key_path.display(),
            paths.cert_path.display()
        );
        run_capture(&cert_command)?;
    } else {
        fs::write(&paths.private_key_path, DEFAULT_PRIVATE_KEY)?;
        fs::write(&paths.cert_path, DEFAULT_CERT)?;
    }
    Ok(())
}

fn tls_ports() -> [&'static str; 6] {
    ["443", "8443", "2096", "2087", "2083", "2053"]
}

async fn is_youtube_accessible(client: &Client, force_warp: bool) -> bool {
    if force_warp {
        return false;
    }

    match client
        .get("https://www.youtube.com")
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        Ok(response) => response.status() == StatusCode::OK,
        Err(_) => match run_capture("curl -o /dev/null -m 3 -s -w '%{http_code}' https://www.youtube.com") {
            Ok(output) => output.trim() == "200",
            Err(_) => false,
        },
    }
}

async fn generate_config(
    client: &Client,
    config: &AppConfig,
    paths: &RuntimePaths,
    private_key: &str,
) -> Result<()> {
    let mut config_json = json!({
        "log": {
            "disabled": true,
            "level": "error",
            "timestamp": true
        },
        "inbounds": [
            {
                "tag": "vmess-ws-in",
                "type": "vmess",
                "listen": "::",
                "listen_port": config.argo_port,
                "users": [{ "uuid": config.uuid }],
                "transport": {
                    "type": "ws",
                    "path": "/vmess-argo",
                    "early_data_header_name": "Sec-WebSocket-Protocol"
                }
            }
        ],
        "endpoints": [
            {
                "type": "wireguard",
                "tag": "wireguard-out",
                "mtu": 1280,
                "address": [
                    "172.16.0.2/32",
                    "2606:4700:110:8dfe:d141:69bb:6b80:925/128"
                ],
                "private_key": "YFYOAdbw1bKTHlNNi+aEjBM3BO7unuFC5rOkMRAz9XY=",
                "peers": [
                    {
                        "address": "engage.cloudflareclient.com",
                        "port": 2408,
                        "public_key": "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=",
                        "allowed_ips": ["0.0.0.0/0", "::/0"],
                        "reserved": [78, 135, 76]
                    }
                ]
            }
        ],
        "outbounds": [{ "type": "direct", "tag": "direct" }],
        "route": {
            "rule_set": [
                {
                    "tag": "netflix",
                    "type": "remote",
                    "format": "binary",
                    "url": "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/sing/geo/geosite/netflix.srs",
                    "download_detour": "direct"
                },
                {
                    "tag": "openai",
                    "type": "remote",
                    "format": "binary",
                    "url": "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/sing/geo/geosite/openai.srs",
                    "download_detour": "direct"
                }
            ],
            "rules": [
                {
                    "rule_set": ["openai", "netflix"],
                    "outbound": "wireguard-out"
                }
            ],
            "final": "direct"
        }
    });

    let inbounds = config_json["inbounds"].as_array_mut().unwrap();

    if let Some(port) = config.reality_port {
        inbounds.push(json!({
            "tag": "vless-in",
            "type": "vless",
            "listen": "::",
            "listen_port": port,
            "users": [{ "uuid": config.uuid, "flow": "xtls-rprx-vision" }],
            "tls": {
                "enabled": true,
                "server_name": "www.iij.ad.jp",
                "reality": {
                    "enabled": true,
                    "handshake": { "server": "www.iij.ad.jp", "server_port": 443 },
                    "private_key": private_key,
                    "short_id": [""]
                }
            }
        }));
    }

    if let Some(port) = config.hy2_port {
        inbounds.push(json!({
            "tag": "hysteria-in",
            "type": "hysteria2",
            "listen": "::",
            "listen_port": port,
            "users": [{ "password": config.uuid }],
            "masquerade": "https://bing.com",
            "tls": {
                "enabled": true,
                "alpn": ["h3"],
                    "certificate_path": paths.cert_path.display().to_string(),
                    "key_path": paths.private_key_path.display().to_string()
            }
        }));
    }

    if let Some(port) = config.tuic_port {
        inbounds.push(json!({
            "tag": "tuic-in",
            "type": "tuic",
            "listen": "::",
            "listen_port": port,
            "users": [{ "uuid": config.uuid }],
            "congestion_control": "bbr",
            "tls": {
                "enabled": true,
                "alpn": ["h3"],
                    "certificate_path": paths.cert_path.display().to_string(),
                    "key_path": paths.private_key_path.display().to_string()
            }
        }));
    }

    if let Some(port) = config.s5_port {
        inbounds.push(json!({
            "tag": "s5-in",
            "type": "socks",
            "listen": "::",
            "listen_port": port,
            "users": [{
                "username": config.uuid.chars().take(8).collect::<String>(),
                "password": config.uuid.chars().rev().take(12).collect::<String>().chars().rev().collect::<String>()
            }]
        }));
    }

    if let Some(port) = config.anytls_port {
        inbounds.push(json!({
            "tag": "anytls-in",
            "type": "anytls",
            "listen": "::",
            "listen_port": port,
            "users": [{ "password": config.uuid }],
            "tls": {
                "enabled": true,
                "certificate_path": paths.cert_path.display().to_string(),
                "key_path": paths.private_key_path.display().to_string()
            }
        }));
    }

    if let Some(port) = config.anyreality_port {
        inbounds.push(json!({
            "tag": "anyreality-in",
            "type": "anytls",
            "listen": "::",
            "listen_port": port,
            "users": [{ "password": config.uuid }],
            "tls": {
                "enabled": true,
                "server_name": "www.iij.ad.jp",
                "reality": {
                    "enabled": true,
                    "handshake": { "server": "www.iij.ad.jp", "server_port": 443 },
                    "private_key": private_key,
                    "short_id": [""]
                }
            }
        }));
    }

    if !is_youtube_accessible(client, config.yt_warpout).await {
        {
            let rule_set = config_json["route"]["rule_set"].as_array_mut().unwrap();
            let exists = rule_set
                .iter()
                .any(|item| item.get("tag") == Some(&Value::String("youtube".to_string())));
            if !exists {
                rule_set.push(json!({
                    "tag": "youtube",
                    "type": "remote",
                    "format": "binary",
                    "url": "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/sing/geo/geosite/youtube.srs",
                    "download_detour": "direct"
                }));
            }
        }

        {
            let rules = config_json["route"]["rules"].as_array_mut().unwrap();
            if let Some(rule) = rules
                .iter_mut()
                .find(|rule| rule.get("outbound") == Some(&Value::String("wireguard-out".to_string())))
            {
                if let Some(rule_set_names) = rule.get_mut("rule_set").and_then(Value::as_array_mut) {
                    if !rule_set_names.iter().any(|item| item.as_str() == Some("youtube")) {
                        rule_set_names.push(json!("youtube"));
                    }
                }
            } else {
                rules.push(json!({
                    "rule_set": ["openai", "netflix", "youtube"],
                    "outbound": "wireguard-out"
                }));
            }
        }

        println!("Add YouTube outbound rule");
    }

    let content = serde_json::to_string_pretty(&config_json)?;
    fs::write(&paths.config_path, content)?;
    Ok(())
}

async fn start_nezha(config: &AppConfig, paths: &RuntimePaths) {
    if config.nezha_server.is_empty() || config.nezha_key.is_empty() {
        println!("NEZHA variable is empty, skipping running");
        return;
    }

    let tls_enabled = tls_ports().contains(&config.nezha_port.as_str()) || tls_ports().iter().any(|port| config.nezha_server.ends_with(&format!(":{}", port)));

    if !config.nezha_port.is_empty() {
        let tls_flag = if tls_enabled { "--tls" } else { "" };
        let command = format!(
            "nohup {} -s {}:{} -p {} {} --disable-auto-update --report-delay 4 --skip-conn --skip-procs >/dev/null 2>&1 &",
            format!("\"{}\"", paths.npm_path.display()),
            config.nezha_server,
            config.nezha_port,
            config.nezha_key,
            tls_flag
        );
        match spawn_background(&command) {
            Ok(_) => {
                println!("npm is running");
                sleep(Duration::from_secs(1)).await;
            }
            Err(error) => eprintln!("npm running error: {}", error),
        }
    } else {
        let config_yaml = format!(
            "client_secret: {}\ndebug: false\ndisable_auto_update: true\ndisable_command_execute: false\ndisable_force_update: true\ndisable_nat: false\ndisable_send_query: false\ngpu: false\ninsecure_tls: true\nip_report_period: 1800\nreport_delay: 4\nserver: {}\nskip_connection_count: true\nskip_procs_count: true\ntemperature: false\ntls: {}\nuse_gitee_to_upgrade: false\nuse_ipv6_country_code: false\nuuid: {}",
            config.nezha_key,
            config.nezha_server,
            if tls_enabled { "true" } else { "false" },
            config.uuid
        );
        if let Err(error) = fs::write(&paths.nezha_config_path, config_yaml) {
            eprintln!("写入哪吒配置失败: {}", error);
            return;
        }
        let command = format!(
            "nohup {} -c \"{}\" >/dev/null 2>&1 &",
            format!("\"{}\"", paths.php_path.display()),
            paths.nezha_config_path.display()
        );
        match spawn_background(&command) {
            Ok(_) => {
                println!("php is running");
                sleep(Duration::from_secs(1)).await;
            }
            Err(error) => eprintln!("php running error: {}", error),
        }
    }
}

async fn start_sing_box(paths: &RuntimePaths) {
    let command = format!(
        "nohup {} run -c \"{}\" >/dev/null 2>&1 &",
        format!("\"{}\"", paths.web_path.display()),
        paths.config_path.display()
    );
    match spawn_background(&command) {
        Ok(_) => {
            println!("web is running");
            sleep(Duration::from_secs(1)).await;
        }
        Err(error) => eprintln!("web running error: {}", error),
    }
}

async fn start_cloudflared(config: &AppConfig, paths: &RuntimePaths) {
    if config.disable_argo || !paths.bot_path.exists() {
        return;
    }

    let args = if Regex::new(r"^[A-Z0-9a-z=]{120,250}$")
        .map(|regex| regex.is_match(&config.argo_auth))
        .unwrap_or(false)
    {
        format!(
            "tunnel --edge-ip-version auto --no-autoupdate --protocol http2 run --token {}",
            config.argo_auth
        )
    } else if config.argo_auth.contains("TunnelSecret") {
        format!(
            "tunnel --edge-ip-version auto --config {} run",
            paths.tunnel_yml_path.display()
        )
    } else {
        format!(
            "tunnel --edge-ip-version auto --no-autoupdate --protocol http2 --logfile {} --loglevel info --url http://localhost:{}",
            paths.boot_log_path.display(),
            config.argo_port
        )
    };

    let command = format!(
        "nohup {} {} >/dev/null 2>&1 &",
        format!("\"{}\"", paths.bot_path.display()),
        args
    );
    match spawn_background(&command) {
        Ok(_) => {
            println!("bot is running");
            sleep(Duration::from_secs(2)).await;
        }
        Err(error) => eprintln!("Error executing command: {}", error),
    }
}

async fn get_argo_domain(config: &AppConfig, paths: &RuntimePaths) -> Option<String> {
    get_argo_domain_with_retry(config, paths, true).await
}

async fn get_argo_domain_with_retry(
    config: &AppConfig,
    paths: &RuntimePaths,
    allow_retry: bool,
) -> Option<String> {
    if config.disable_argo {
        return None;
    }

    if !config.argo_auth.is_empty() && !config.argo_domain.is_empty() {
        println!("ARGO_DOMAIN: {}", config.argo_domain);
        return Some(config.argo_domain.clone());
    }

    match fs::read_to_string(&paths.boot_log_path) {
        Ok(content) => {
            let regex = Regex::new(r"https?://([^ ]*trycloudflare\.com)/?").ok()?;
            if let Some(domain) = regex
                .captures_iter(&content)
                .next()
                .and_then(|capture| capture.get(1))
                .map(|match_data| match_data.as_str().to_string())
            {
                println!("ArgoDomain: {}", domain);
                return Some(domain);
            }
        }
        Err(error) => {
            eprintln!("Error reading boot.log: {}", error);
            if !allow_retry {
                return None;
            }
        }
    }

    if !allow_retry {
        return None;
    }

    println!("ArgoDomain not found, re-running bot to obtain ArgoDomain");
    remove_path_if_exists(&paths.boot_log_path);
    let _ = run_capture(&format!("pkill -f '{}' >/dev/null 2>&1", regex::escape(&paths.bot_path.display().to_string())));
    sleep(Duration::from_secs(1)).await;

    let args = format!(
        "tunnel --edge-ip-version auto --no-autoupdate --protocol http2 --logfile {} --loglevel info --url http://localhost:{}",
        paths.boot_log_path.display(),
        config.argo_port
    );
    let command = format!(
        "nohup {} {} >/dev/null 2>&1 &",
        format!("\"{}\"", paths.bot_path.display()),
        args
    );
    let _ = spawn_background(&command);
    println!("bot is running.");
    sleep(Duration::from_secs(6)).await;
    Box::pin(get_argo_domain_with_retry(config, paths, false)).await
}

async fn get_text_with_fallback(client: &Client, urls: &[&str], timeout_secs: u64) -> Option<String> {
    for url in urls {
        if let Ok(response) = client
            .get(*url)
            .timeout(Duration::from_secs(timeout_secs))
            .send()
            .await
        {
            if let Ok(ok) = response.error_for_status() {
                if let Ok(text) = ok.text().await {
                    let trimmed = text.trim().to_string();
                    if !trimmed.is_empty() {
                        return Some(trimmed);
                    }
                }
            }
        }
    }
    None
}

async fn get_server_ip(client: &Client) -> String {
    if let Some(ipv4) = get_text_with_fallback(client, &["http://ipv4.ip.sb", "https://ipv4.ip.sb"], 3).await {
        return ipv4;
    }

    if let Ok(output) = run_capture("curl -sm 3 ipv4.ip.sb") {
        let trimmed = output.trim().to_string();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }

    if let Some(ipv6) = get_text_with_fallback(client, &["http://ipv6.ip.sb", "https://ipv6.ip.sb"], 3).await {
        return format!("[{}]", ipv6);
    }

    if let Ok(output) = run_capture("curl -sm 3 ipv6.ip.sb") {
        let trimmed = output.trim().to_string();
        if !trimmed.is_empty() {
            return format!("[{}]", trimmed);
        }
    }

    String::new()
}

async fn get_meta_info(client: &Client) -> String {
    if let Ok(response) = client
        .get("https://api.ip.sb/geoip")
        .header("User-Agent", "Mozilla/5.0")
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        if let Ok(value) = response.json::<Value>().await {
            let country = value.get("country_code").and_then(Value::as_str).unwrap_or_default();
            let isp = value.get("isp").and_then(Value::as_str).unwrap_or_default();
            if !country.is_empty() && !isp.is_empty() {
                return format!("{}-{}", country, isp).replace(' ', "_");
            }
        }
    }

    if let Ok(response) = client
        .get("http://ip-api.com/json")
        .header("User-Agent", "Mozilla/5.0")
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        if let Ok(value) = response.json::<Value>().await {
            let status = value.get("status").and_then(Value::as_str).unwrap_or_default();
            let country = value.get("countryCode").and_then(Value::as_str).unwrap_or_default();
            let org = value.get("org").and_then(Value::as_str).unwrap_or_default();
            if status == "success" && !country.is_empty() && !org.is_empty() {
                return format!("{}-{}", country, org).replace(' ', "_");
            }
        }
    }

    "Unknown".to_string()
}

async fn send_telegram(client: &Client, config: &AppConfig, paths: &RuntimePaths) {
    if config.bot_token.is_empty() || config.chat_id.is_empty() {
        println!("TG variables is empty,Skipping push nodes to TG");
        return;
    }

    let message = match fs::read_to_string(&paths.sub_path) {
        Ok(content) => content,
        Err(error) => {
            eprintln!("读取 sub.txt 失败: {}", error);
            return;
        }
    };

    let escaped_name = Regex::new(r"([_\*\[\]()~`>#+=|{}.!\-])")
        .map(|regex| regex.replace_all(&config.name, r"\\$1").to_string())
        .unwrap_or_else(|_| config.name.clone());

    let params = [
        ("chat_id", config.chat_id.clone()),
        (
            "text",
            format!("**{}节点推送通知**\n```\n{}\n```", escaped_name, message),
        ),
        ("parse_mode", "MarkdownV2".to_string()),
    ];

    match client
        .post(format!("https://api.telegram.org/bot{}/sendMessage", config.bot_token))
        .query(&params)
        .send()
        .await
    {
        Ok(_) => println!("Telegram message sent successfully"),
        Err(error) => eprintln!("Failed to send Telegram message {}", error),
    }
}

async fn upload_nodes(client: &Client, config: &AppConfig, paths: &RuntimePaths) {
    if config.upload_url.is_empty() {
        return;
    }

    if !config.project_url.is_empty() {
        let subscription_url = format!("{}/{}", config.project_url.trim_end_matches('/'), config.sub_path);
        let payload = json!({ "subscription": [subscription_url] });
        if let Ok(response) = client
            .post(format!("{}/api/add-subscriptions", config.upload_url))
            .json(&payload)
            .send()
            .await
        {
            if response.status().is_success() {
                println!("Subscription uploaded successfully");
            }
        }
        return;
    }

    let content = match fs::read_to_string(&paths.list_path) {
        Ok(content) => content,
        Err(_) => return,
    };

    let nodes: Vec<String> = content
        .lines()
        .filter(|line| should_upload_node(line))
        .map(ToString::to_string)
        .collect();

    if nodes.is_empty() {
        return;
    }

    let payload = json!({ "nodes": nodes });
    if let Ok(response) = client
        .post(format!("{}/api/add-nodes", config.upload_url))
        .json(&payload)
        .send()
        .await
    {
        if response.status().is_success() {
            println!("Subscription uploaded successfully");
        }
    }
}

async fn add_visit_task(client: &Client, config: &AppConfig) {
    if !config.auto_access || config.project_url.is_empty() {
        println!("Skipping adding automatic access task");
        return;
    }

    let payload = json!({ "url": config.project_url });
    match client
        .post("https://keep.gvrander.eu.org/add-url")
        .json(&payload)
        .send()
        .await
    {
        Ok(_) => println!("automatic access task added successfully"),
        Err(error) => eprintln!("添加URL失败: {}", error),
    }
}

fn format_node_name(config: &AppConfig, isp: &str) -> String {
    if config.name.trim().is_empty() {
        isp.to_string()
    } else {
        format!("{}-{}", config.name.trim(), isp)
    }
}

async fn generate_links(
    client: &Client,
    config: &AppConfig,
    paths: &RuntimePaths,
    data: Arc<RwLock<AppData>>,
    argo_domain: Option<String>,
    public_key: &str,
) -> Result<()> {
    let server_ip = get_server_ip(client).await;
    let isp = get_meta_info(client).await;
    let node_name = format_node_name(config, &isp);

    sleep(Duration::from_secs(2)).await;

    let mut sub_txt = String::new();

    if !config.disable_argo {
        if let Some(domain) = argo_domain.as_ref() {
            let vmess_payload = json!({
                "v": "2",
                "ps": node_name,
                "add": config.cfip,
                "port": config.cfport,
                "id": config.uuid,
                "aid": "0",
                "scy": "auto",
                "net": "ws",
                "type": "none",
                "host": domain,
                "path": "/vmess-argo?ed=2560",
                "tls": "tls",
                "sni": domain,
                "alpn": "",
                "fp": "firefox"
            });
            let encoded = BASE64.encode(serde_json::to_string(&vmess_payload)?);
            sub_txt.push_str(&format!("vmess://{}", encoded));
        }
    }

    if let Some(port) = config.tuic_port {
        sub_txt.push_str(&format!(
            "\ntuic://{}:@{}:{}?sni=www.bing.com&congestion_control=bbr&udp_relay_mode=native&alpn=h3&allow_insecure=1#{}",
            config.uuid, server_ip, port, node_name
        ));
    }
    if let Some(port) = config.hy2_port {
        sub_txt.push_str(&format!(
            "\nhysteria2://{}@{}:{}/?sni=www.bing.com&insecure=1&alpn=h3&obfs=none#{}",
            config.uuid, server_ip, port, node_name
        ));
    }
    if let Some(port) = config.reality_port {
        sub_txt.push_str(&format!(
            "\nvless://{}@{}:{}?encryption=none&flow=xtls-rprx-vision&security=reality&sni=www.iij.ad.jp&fp=firefox&pbk={}&type=tcp&headerType=none#{}",
            config.uuid, server_ip, port, public_key, node_name
        ));
    }
    if let Some(port) = config.anytls_port {
        sub_txt.push_str(&format!(
            "\nanytls://{}@{}:{}?security=tls&sni={}&fp=chrome&insecure=1&allowInsecure=1#{}",
            config.uuid, server_ip, port, server_ip, node_name
        ));
    }
    if let Some(port) = config.anyreality_port {
        sub_txt.push_str(&format!(
            "\nanytls://{}@{}:{}?security=reality&sni=www.iij.ad.jp&fp=chrome&pbk={}&type=tcp&headerType=none#{}",
            config.uuid, server_ip, port, public_key, node_name
        ));
    }
    if let Some(port) = config.s5_port {
        let auth = format!(
            "{}:{}",
            config.uuid.chars().take(8).collect::<String>(),
            config.uuid.chars().rev().take(12).collect::<String>().chars().rev().collect::<String>()
        );
        sub_txt.push_str(&format!(
            "\nsocks://{}@{}:{}#{}",
            BASE64.encode(auth),
            server_ip,
            port,
            node_name
        ));
    }

    let encoded_sub = BASE64.encode(sub_txt.as_bytes());
    fs::write(&paths.sub_path, &encoded_sub)?;
    fs::write(&paths.list_path, &sub_txt)?;

    {
        let mut guard = data.write().await;
        guard.sub_base64 = encoded_sub.clone();
    }

    println!("\x1b[32m{}\x1b[0m", encoded_sub);
    println!("\x1b[35mLogs will be deleted in 90 seconds,you can copy the above nodes\x1b[0m");
    println!("{} saved successfully", paths.sub_path.display());

    send_telegram(client, config, paths).await;
    upload_nodes(client, config, paths).await;
    Ok(())
}

async fn clean_files(config: AppConfig, paths: RuntimePaths) {
    sleep(Duration::from_secs(90)).await;
    let mut files = vec![
        paths.boot_log_path.clone(),
        paths.config_path.clone(),
        paths.list_path.clone(),
        paths.web_path.clone(),
        paths.bot_path.clone(),
        paths.php_path.clone(),
        paths.npm_path.clone(),
    ];

    if !config.nezha_port.is_empty() {
        files.push(paths.npm_path.clone());
    } else if !config.nezha_server.is_empty() && !config.nezha_key.is_empty() {
        files.push(paths.php_path.clone());
    }

    for path in files {
        remove_path_if_exists(&path);
    }

    print!("\x1bc");
    let _ = std::io::stdout().flush();
    println!("App is running");
    println!("Thank you for using this script, enjoy!");
}

async fn root_handler(State(state): State<HttpState>) -> Response {
    match fs::read_to_string(&state.root_html_path) {
        Ok(content) => Html(content).into_response(),
        Err(_) => Html("Hello world!<br><br>You can access /{SUB_PATH}(Default: /sub) get your nodes!".to_string()).into_response(),
    }
}

async fn sub_handler(State(state): State<HttpState>) -> Response {
    let content = state.data.read().await.sub_base64.clone();
    if content.is_empty() {
        return (StatusCode::NOT_FOUND, "subscription not ready").into_response();
    }

    let mut response = content.into_response();
    response.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response
}

async fn start_http_server(config: AppConfig, data: Arc<RwLock<AppData>>) -> Result<()> {
    let current_dir = env::current_dir()?;
    let root_html_path = {
        let direct = current_dir.join("index.html");
        if direct.exists() {
            direct
        } else {
            current_dir.join("rust").join("index.html")
        }
    };
    let state = HttpState { data, root_html_path };
    let app = Router::new()
        .route("/", get(root_handler))
        .route(&format!("/{}", config.sub_path), get(sub_handler))
        .with_state(state);

    let listener = TcpListener::bind(("0.0.0.0", config.port))
        .await
        .with_context(|| format!("监听端口失败: {}", config.port))?;
    println!("server is running on port:{}!", config.port);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn download_files_and_prepare(client: &Client, config: &AppConfig, paths: &RuntimePaths) -> Result<(String, String)> {
    for (name, url) in get_files_for_architecture(config) {
        let path = config.file_path.join(name);
        download_file(client, &path, &url).await?;
    }

    if !config.nezha_server.is_empty() && !config.nezha_key.is_empty() {
        if !config.nezha_port.is_empty() {
            set_executable(&paths.npm_path);
        } else {
            set_executable(&paths.php_path);
        }
    }
    set_executable(&paths.web_path);
    set_executable(&paths.bot_path);

    let keypair = load_or_generate_keypair(paths)?;
    ensure_certificate(paths)?;
    generate_config(client, config, paths, &keypair.0).await?;
    Ok(keypair)
}

async fn start_server_flow(client: Client, config: AppConfig, paths: RuntimePaths, data: Arc<RwLock<AppData>>) -> Result<()> {
    create_running_dir(&config.file_path)?;
    delete_nodes(&client, &config, &paths).await;
    cleanup_old_files(&paths);
    write_argo_config(&config, &paths)?;

    let (_private_key, public_key) = download_files_and_prepare(&client, &config, &paths).await?;
    start_nezha(&config, &paths).await;
    start_sing_box(&paths).await;
    start_cloudflared(&config, &paths).await;
    sleep(Duration::from_secs(5)).await;

    let argo_domain = get_argo_domain(&config, &paths).await;
    generate_links(&client, &config, &paths, data, argo_domain, &public_key).await?;
    add_visit_task(&client, &config).await;
    tokio::spawn(clean_files(config, paths));
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();

    let config = config_from_env();
    let paths = runtime_paths(&config);
    let client = Client::builder()
        .danger_accept_invalid_certs(true)
        .build()
        .context("创建 HTTP 客户端失败")?;
    let data = Arc::new(RwLock::new(AppData::default()));

    let server_handle = tokio::spawn(start_http_server(config.clone(), data.clone()));
    if let Err(error) = start_server_flow(client, config, paths, data).await {
        eprintln!("启动流程失败: {}", error);
    }

    match server_handle.await {
        Ok(result) => {
            if let Err(error) = result {
                eprintln!("HTTP 服务失败: {}", error);
            }
        }
        Err(error) => eprintln!("HTTP 任务异常: {}", error),
    }

    Ok(())
}
