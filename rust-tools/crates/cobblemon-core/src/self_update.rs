use crate::hash::{compute_sha256, compute_sha256_bytes};
use crate::net::{download_file, is_safe_https_url};
use crate::schema::{SelfUpdateCheckResult, UpdaterExeInfo};
use anyhow::{bail, Result};
use chrono::Utc;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemverParts {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<String>,
}

pub fn parse_semver(raw: &str) -> Option<SemverParts> {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix('v').or_else(|| s.strip_prefix('V')) {
        s = rest;
    }
    if let Some(idx) = s.find('+') {
        s = &s[..idx];
    }
    let (core, pre) = match s.find('-') {
        Some(idx) => {
            let p_str = &s[idx + 1..];
            let list: Vec<String> = p_str
                .split('.')
                .filter(|x| !x.is_empty())
                .map(|x| x.to_string())
                .collect();
            (&s[..idx], list)
        }
        None => (s, Vec::new()),
    };
    let nums: Vec<&str> = core.split('.').collect();
    if nums.is_empty() || nums.len() > 4 {
        return None;
    }
    let major = nums[0].parse::<u64>().ok()?;
    let minor = nums.get(1).map(|x| x.parse::<u64>().ok()).unwrap_or(Some(0))?;
    let patch = nums.get(2).map(|x| x.parse::<u64>().ok()).unwrap_or(Some(0))?;
    Some(SemverParts {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn compare_semver(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (Some(pa), Some(pb)) = (parse_semver(a), parse_semver(b)) else {
        return a.trim().to_lowercase().cmp(&b.trim().to_lowercase());
    };
    if pa.major != pb.major {
        return pa.major.cmp(&pb.major);
    }
    if pa.minor != pb.minor {
        return pa.minor.cmp(&pb.minor);
    }
    if pa.patch != pb.patch {
        return pa.patch.cmp(&pb.patch);
    }
    match (pa.pre.is_empty(), pb.pre.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            let n = pa.pre.len().min(pb.pre.len());
            for i in 0..n {
                let ia = &pa.pre[i];
                let ib = &pb.pre[i];
                match (ia.parse::<u64>(), ib.parse::<u64>()) {
                    (Ok(na), Ok(nb)) if na != nb => return na.cmp(&nb),
                    (Ok(_), Err(_)) => return Ordering::Less,
                    (Err(_), Ok(_)) => return Ordering::Greater,
                    _ if ia != ib => return ia.to_lowercase().cmp(&ib.to_lowercase()),
                    _ => {}
                }
            }
            pa.pre.len().cmp(&pb.pre.len())
        }
    }
}

pub fn check_self_update(
    info: Option<&UpdaterExeInfo>,
    current_exe: &Path,
    current_version: &str,
) -> SelfUpdateCheckResult {
    let mut res = SelfUpdateCheckResult {
        current_version: current_version.to_string(),
        ..Default::default()
    };
    let Some(exe) = info else {
        return res;
    };
    if !is_safe_https_url(&exe.url) {
        return res;
    }

    res.latest_version = exe.version.trim().to_string();
    res.url = exe.url.trim().to_string();
    res.expected_sha256 = exe.sha256.trim().to_lowercase();
    res.expected_size = exe.size;

    if !res.latest_version.is_empty() {
        res.has_update = compare_semver(&res.latest_version, current_version)
            == std::cmp::Ordering::Greater;
        return res;
    }

    if !res.expected_sha256.is_empty() && current_exe.is_file() {
        if let Ok(local_sha) = compute_sha256(current_exe) {
            if !local_sha.eq_ignore_ascii_case(&res.expected_sha256) {
                res.has_update = true;
                res.is_legacy_versionless = true;
            }
        }
    }
    res
}

pub fn is_directory_writable(dir: &Path) -> bool {
    if !dir.exists() && std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".cobblemon-probe-{}.tmp", std::process::id()));
    match std::fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn validate_executable_file(
    path: &Path,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<()> {
    if !path.is_file() {
        bail!("找不到下載的更新器檔案。");
    }
    let len = std::fs::metadata(path)?.len();
    if len < 4096 {
        bail!("更新器檔案過小 ({len} bytes)。");
    }
    if expected_size > 0 && len != expected_size {
        bail!("更新器檔案大小不符（預期 {expected_size}，實際 {len}）。");
    }

    let mut f = File::open(path)?;
    let mut hdr = [0u8; 4];
    let n = f.read(&mut hdr)?;
    #[cfg(windows)]
    {
        if n < 2 || hdr[0] != 0x4D || hdr[1] != 0x5A {
            bail!("缺少 Windows PE MZ 標頭。");
        }
    }
    #[cfg(unix)]
    {
        if n < 4 || hdr != [0x7F, b'E', b'L', b'F'] {
            bail!("缺少 Linux ELF 標頭。");
        }
    }

    if !expected_sha256.trim().is_empty() {
        let actual = compute_sha256(path)?;
        if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
            bail!("SHA-256 校驗失敗（預期 {}，實際 {}）。", expected_sha256, actual);
        }
    }
    Ok(())
}

pub fn get_updates_root_dir(app_tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{app_tag}SelfUpdate"))
}

pub fn get_log_file_path(log_file_name: &str) -> PathBuf {
    let safe = Path::new(log_file_name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "cobblemon-self-update.log".to_string());
    std::env::temp_dir().join(safe)
}

pub fn reset_log(header: &str, log_file_name: &str) {
    let p = get_log_file_path(log_file_name);
    let _ = std::fs::write(&p, format!("=== {header} ({}) ===\r\n", Utc::now().to_rfc3339()));
}

pub fn append_log(msg: &str, log_file_name: &str) {
    let p = get_log_file_path(log_file_name);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "[{}] [App] {msg}\r", Utc::now().to_rfc3339());
    }
}

pub fn cleanup_stale_artifacts(current_exe: &Path, app_tag: &str) {
    let bak = current_exe.with_extension("exe.bak");
    let new_f = current_exe.with_extension("exe.new");
    let _ = std::fs::remove_file(bak);
    let _ = std::fs::remove_file(new_f);
    // Also remove literal `<exe>.bak` and `<exe>.new`
    let mut lit_bak = current_exe.as_os_str().to_os_string();
    lit_bak.push(".bak");
    let _ = std::fs::remove_file(PathBuf::from(lit_bak));
    let mut lit_new = current_exe.as_os_str().to_os_string();
    lit_new.push(".new");
    let _ = std::fs::remove_file(PathBuf::from(lit_new));

    let root = get_updates_root_dir(app_tag);
    if let Ok(entries) = std::fs::read_dir(&root) {
        let now = SystemTime::now();
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir()
                && e.file_name().to_string_lossy().starts_with("upd-")
            {
                if let Ok(meta) = p.metadata() {
                    if let Ok(modified) = meta.modified() {
                        if now.duration_since(modified).unwrap_or_default()
                            > Duration::from_secs(24 * 3600)
                        {
                            let _ = std::fs::remove_dir_all(&p);
                        }
                    }
                }
            }
        }
    }
}

pub fn download_and_verify_self_update<F>(
    check: &SelfUpdateCheckResult,
    work_dir: &Path,
    staged_name: &str,
    user_agent: &str,
    on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(u64, u64, f64),
{
    std::fs::create_dir_all(work_dir)?;
    let staged = work_dir.join(staged_name);
    let res = (|| -> Result<PathBuf> {
        download_file(&check.url, &staged, check.expected_size, user_agent, on_progress)?;
        validate_executable_file(&staged, check.expected_size, &check.expected_sha256)?;
        Ok(staged.clone())
    })();
    if res.is_err() {
        let _ = std::fs::remove_dir_all(work_dir);
    }
    res
}

#[derive(Debug, Clone)]
pub struct SelfUpdateScriptOptions {
    pub pid: u32,
    pub target_exe: PathBuf,
    pub downloaded_exe: PathBuf,
    pub expected_sha256: String,
    pub relaunch_exe: PathBuf,
    pub relaunch_args: String,
    pub work_dir: PathBuf,
    pub log_file_name: String,
    pub mutex_prefix: String,
    pub max_wait_iterations: u32,
    pub max_backup_retries: u32,
    pub max_copy_retries: u32,
    pub skip_alive_check: bool,
    pub skip_relaunch_on_failure: bool,
    pub keep_work_dir_on_exit: bool,
}

fn esc_ps_single(v: &str) -> String {
    v.replace(['\r', '\n'], "").replace('\'', "''")
}

fn short_hash(s: &str) -> String {
    compute_sha256_bytes(s.as_bytes())[..12].to_string()
}

pub fn build_powershell_script(opts: &SelfUpdateScriptOptions) -> String {
    let t_clean = opts
        .target_exe
        .to_string_lossy()
        .trim_end_matches(&['\\', '/'][..])
        .to_string();
    let r_clean = opts
        .relaunch_exe
        .to_string_lossy()
        .trim_end_matches(&['\\', '/'][..])
        .to_string();
    let w_clean = opts
        .work_dir
        .to_string_lossy()
        .trim_end_matches(&['\\', '/'][..])
        .to_string();
    let d_clean = opts.downloaded_exe.to_string_lossy().to_string();
    let log_name = Path::new(&opts.log_file_name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "cobblemon-self-update.log".to_string());
    let mutex_name = format!(
        "Local\\{}-SelfUpdate-{}",
        opts.mutex_prefix,
        short_hash(&t_clean.to_lowercase())
    );
    let max_wait = opts.max_wait_iterations.max(1);
    let max_bak = opts.max_backup_retries.max(1);
    let max_copy = opts.max_copy_retries.max(1);

    let mut lines = Vec::new();
    let mut l = |s: &str| lines.push(s.to_string());
    l("$ErrorActionPreference = 'Stop'");
    l("try { Set-Location $env:TEMP } catch {}");
    l(&format!("$targetPid = {}", opts.pid));
    l(&format!("$targetExe = '{}'", esc_ps_single(&t_clean)));
    l(&format!("$downloadedExe = '{}'", esc_ps_single(&d_clean)));
    l(&format!(
        "$expectedSha256 = '{}'",
        esc_ps_single(&opts.expected_sha256.trim().to_lowercase())
    ));
    l(&format!("$relaunchExe = '{}'", esc_ps_single(&r_clean)));
    l(&format!(
        "$relaunchArgs = '{}'",
        esc_ps_single(&opts.relaunch_args)
    ));
    l(&format!("$workDir = '{}'", esc_ps_single(&w_clean)));
    l("$bakExe = \"$targetExe.bak\"");
    l(&format!(
        "$logFile = Join-Path $env:TEMP '{}'",
        esc_ps_single(&log_name)
    ));
    l("$startedFlag = Join-Path $workDir 'ps-started.flag'");
    l(&format!(
        "$skipAliveCheck = {}",
        if opts.skip_alive_check { "$true" } else { "$false" }
    ));
    l(&format!(
        "$skipRelaunchOnFailure = {}",
        if opts.skip_relaunch_on_failure {
            "$true"
        } else {
            "$false"
        }
    ));
    l(&format!(
        "$keepWorkDir = {}",
        if opts.keep_work_dir_on_exit {
            "$true"
        } else {
            "$false"
        }
    ));
    l("try { Set-Content -LiteralPath $startedFlag -Value $PID -ErrorAction SilentlyContinue } catch {}");
    l("function Write-UpdLog([string]$msg) { Add-Content -LiteralPath $logFile -Encoding UTF8 -Value (\"[\" + (Get-Date -Format \"s\") + \"] [PS] \" + $msg) -ErrorAction SilentlyContinue }");
    l("$mutex = $null");
    l("$hasLock = $false");
    l(&format!(
        "try {{ $mutex = New-Object System.Threading.Mutex($false, \"{mutex_name}\"); $hasLock = $mutex.WaitOne(0, $false) }} catch [System.Threading.AbandonedMutexException] {{ $hasLock = $true }} catch {{ $hasLock = $true }}"
    ));
    l("if (-not $hasLock) { Write-UpdLog 'Duplicate updater exiting'; exit 0 }");
    l("Write-UpdLog \"=== PowerShell self-updater started (PID=$PID) ===\"");
    l("function Invoke-Relaunch([string]$exe, [string]$wd, [string]$argsText) {");
    l("  Start-Sleep -Milliseconds 900");
    l("  Unblock-File -LiteralPath $exe -ErrorAction SilentlyContinue");
    l("  $expectedProcName = [System.IO.Path]::GetFileNameWithoutExtension($exe)");
    l("  $launched = $false");
    l("  try { $sh = New-Object -ComObject WScript.Shell; $sh.CurrentDirectory = $wd; $cl = '\"' + $exe + '\"' + $(if ($argsText) { ' ' + $argsText } else { '' }); [void]$sh.Run($cl, 1, $false); $launched = $true; Write-UpdLog 'Relaunch invoked via WScript.Shell' } catch { Write-UpdLog ('WScript relaunch failed: ' + $_.Exception.Message) }");
    l("  if (-not $launched) { try { if ($argsText) { Start-Process -FilePath $exe -ArgumentList $argsText -WorkingDirectory $wd } else { Start-Process -FilePath $exe -WorkingDirectory $wd }; $launched = $true } catch { $sc = '/d /c start \"\" \"' + $exe + '\"' + $(if ($argsText) { ' ' + $argsText } else { '' }); Start-Process -FilePath 'cmd.exe' -ArgumentList $sc -WorkingDirectory $wd -WindowStyle Hidden } }");
    l("  if ((-not $skipAliveCheck) -and $exe.EndsWith('.exe', [System.StringComparison]::OrdinalIgnoreCase)) {");
    l("    Start-Sleep -Milliseconds 2500");
    l("    $alive = Get-Process -ErrorAction SilentlyContinue | Where-Object { ($_.Path -and $_.Path.Equals($exe, [System.StringComparison]::OrdinalIgnoreCase)) -or ($expectedProcName -and $_.ProcessName -eq $expectedProcName) }");
    l("    if (-not $alive) { Write-UpdLog 'Relaunch process not alive after 2.5s; retrying'; try { if ($argsText) { Start-Process -FilePath $exe -ArgumentList $argsText -WorkingDirectory $wd } else { Start-Process -FilePath $exe -WorkingDirectory $wd } } catch { Write-UpdLog ('Retry failed: ' + $_.Exception.Message) } }");
    l("    else { Write-UpdLog 'Relaunch verified alive' }");
    l("  }");
    l("}");
    l("try {");
    l(&format!("  for ($i = 0; $i -lt {max_wait}; $i++) {{"));
    l("    $m = if ($targetPid -gt 0) { Get-Process -Id $targetPid -ErrorAction SilentlyContinue } else { $null }");
    l("    $sp = Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.Equals($targetExe, [System.StringComparison]::OrdinalIgnoreCase) }");
    l("    if (-not $m -and -not $sp) { break }; Start-Sleep -Milliseconds 500 }");
    l("  Start-Sleep -Milliseconds 400");
    l("  $bakCreated = $false");
    l(&format!(
        "  if (Test-Path -LiteralPath $targetExe) {{ for ($r = 0; $r -lt {max_bak}; $r++) {{ try {{ Move-Item -LiteralPath $targetExe -Destination $bakExe -Force; $bakCreated = $true; break }} catch {{ Start-Sleep -Milliseconds 500 }} }}; if (-not $bakCreated) {{ Copy-Item -LiteralPath $targetExe -Destination $bakExe -Force -ErrorAction SilentlyContinue; if (Test-Path -LiteralPath $bakExe) {{ $bakCreated = $true }} }} }}"
    ));
    l("  $copied = $false");
    l(&format!("  for ($retry = 0; $retry -lt {max_copy}; $retry++) {{"));
    l("    try { Copy-Item -LiteralPath $downloadedExe -Destination $targetExe -Force; if ((Get-Item -LiteralPath $targetExe).Length -eq (Get-Item -LiteralPath $downloadedExe).Length) { if ((-not $expectedSha256) -or ((Get-FileHash -LiteralPath $targetExe -Algorithm SHA256).Hash.ToLowerInvariant() -eq $expectedSha256)) { $copied = $true; break } } } catch { Write-UpdLog ('Copy retry ' + $retry + ': ' + $_.Exception.Message) }");
    l("    Start-Sleep -Milliseconds 500 }");
    l("  if (-not $copied) { Write-UpdLog 'FATAL: Copy/verify failed; restoring backup'; if (Test-Path -LiteralPath $bakExe) { try { Move-Item -LiteralPath $bakExe -Destination $targetExe -Force } catch { Copy-Item -LiteralPath $bakExe -Destination $targetExe -Force -ErrorAction SilentlyContinue } }; if ((-not $skipRelaunchOnFailure) -and (Test-Path -LiteralPath $relaunchExe)) { Invoke-Relaunch $relaunchExe (Split-Path -Parent $relaunchExe) '' }; exit 1 }");
    l("  Remove-Item -LiteralPath $bakExe -Force -ErrorAction SilentlyContinue");
    l("  Unblock-File -LiteralPath $targetExe -ErrorAction SilentlyContinue");
    l("  Invoke-Relaunch $relaunchExe (Split-Path -Parent $relaunchExe) $relaunchArgs");
    l("  Start-Sleep -Milliseconds 400; Write-UpdLog 'Self-update finished'");
    l("} catch { Write-UpdLog ('FATAL: ' + $_.Exception.Message); if (Test-Path -LiteralPath $bakExe) { try { Move-Item -LiteralPath $bakExe -Destination $targetExe -Force } catch {} }; exit 1 }");
    l("finally { if (-not $keepWorkDir) { try { Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue } catch {} }; if ($hasLock -and $mutex) { try { $mutex.ReleaseMutex() } catch {} }; if ($mutex) { try { $mutex.Dispose() } catch {} } }");
    lines.join("\r\n") + "\r\n"
}

fn wait_for_flag(flag: &Path, timeout_ms: u64) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    while std::time::Instant::now() < deadline {
        if flag.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    flag.exists()
}

#[cfg(windows)]
pub fn spawn_and_verify_helper(opts: &SelfUpdateScriptOptions, timeout_ms: u64) -> Result<String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let timeout = if timeout_ms == 0 { 3500 } else { timeout_ms };
    std::fs::create_dir_all(&opts.work_dir)?;
    let flag = opts.work_dir.join("ps-started.flag");
    let _ = std::fs::remove_file(&flag);

    let script_path = opts.work_dir.join("apply-update.ps1");
    let script = build_powershell_script(opts);
    // Write UTF-8 with BOM for Windows PowerShell 5.1 Chinese path compatibility
    let mut ps_bytes = vec![0xEF, 0xBB, 0xBF];
    ps_bytes.extend_from_slice(script.as_bytes());
    std::fs::write(&script_path, &ps_bytes)?;

    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let ps_exe = PathBuf::from(&sys_root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let ps_cmd_exe = if ps_exe.exists() {
        ps_exe.to_string_lossy().to_string()
    } else {
        "powershell.exe".to_string()
    };
    let ws_exe = PathBuf::from(&sys_root).join(r"System32\wscript.exe");
    let ws_cmd_exe = if ws_exe.exists() {
        ws_exe.to_string_lossy().to_string()
    } else {
        "wscript.exe".to_string()
    };

    // Tier 1: wscript VBS (UTF-16 LE BOM)
    let ps_cmd = format!(
        "\"{}\" -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
        ps_cmd_exe,
        script_path.to_string_lossy()
    );
    let vbs_text = format!(
        "CreateObject(\"WScript.Shell\").Run \"{}\", 0, False\r\n",
        ps_cmd.replace('"', "\"\"")
    );
    let vbs_path = opts.work_dir.join("launch-update.vbs");
    let mut vbs_bytes = vec![0xFFu8, 0xFEu8];
    for u in vbs_text.encode_utf16() {
        vbs_bytes.extend_from_slice(&u.to_le_bytes());
    }
    if std::fs::write(&vbs_path, &vbs_bytes).is_ok() {
        let spawn_res = Command::new(&ws_cmd_exe)
            .args(["//B", "//Nologo", &vbs_path.to_string_lossy()])
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        if spawn_res.is_ok() {
            append_log("Tier1 wscript spawned", &opts.log_file_name);
            if wait_for_flag(&flag, timeout) {
                append_log("Verified via wscript", &opts.log_file_name);
                return Ok("wscript".to_string());
            }
        }
    }

    // Tier 2: Direct hidden powershell.exe
    let spawn_ps = Command::new(&ps_cmd_exe)
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script_path.to_string_lossy(),
        ])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if spawn_ps.is_ok() {
        append_log("Tier2 powershell spawned", &opts.log_file_name);
        if wait_for_flag(&flag, timeout) {
            append_log("Verified via powershell", &opts.log_file_name);
            return Ok("powershell".to_string());
        }
    }

    // Tier 3: cmd.exe /d /c start
    let cmd_arg = format!(
        "/d /c start \"\" /min \"{}\" -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
        ps_cmd_exe,
        script_path.to_string_lossy()
    );
    let spawn_cmd = Command::new("cmd.exe")
        .raw_arg(&cmd_arg)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if spawn_cmd.is_ok() {
        append_log("Tier3 cmd spawned", &opts.log_file_name);
        if wait_for_flag(&flag, timeout) {
            append_log("Verified via cmd", &opts.log_file_name);
            return Ok("cmd".to_string());
        }
    }

    bail!(
        "無法啟動背景自更新程序。診斷日誌：{}",
        get_log_file_path(&opts.log_file_name).display()
    )
}

#[cfg(not(windows))]
pub fn spawn_and_verify_helper(opts: &SelfUpdateScriptOptions, _timeout_ms: u64) -> Result<String> {
    use std::os::unix::fs::PermissionsExt;
    // Atomic rename swap on Unix
    let bak = opts.target_exe.with_extension("bak");
    if opts.target_exe.exists() {
        let _ = std::fs::copy(&opts.target_exe, &bak);
    }
    let mut perms = std::fs::metadata(&opts.downloaded_exe)?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&opts.downloaded_exe, perms)?;
    std::fs::rename(&opts.downloaded_exe, &opts.target_exe)?;
    let _ = std::fs::remove_file(&bak);
    if !opts.relaunch_exe.as_os_str().is_empty() {
        let mut cmd = std::process::Command::new(&opts.relaunch_exe);
        for tok in opts.relaunch_args.split_whitespace() {
            cmd.arg(tok);
        }
        let _ = cmd.spawn();
    }
    Ok("unix-atomic-rename".to_string())
}
