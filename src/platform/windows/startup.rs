use anyhow::{Context, Result, ensure};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "ClipDock";

fn command() -> Result<String> {
    let exe = std::env::current_exe()?;
    let path = exe.to_str().context("无法读取程序路径")?;
    Ok(format!("\"{path}\""))
}

pub fn enabled() -> Result<bool> {
    match CURRENT_USER.open(RUN).and_then(|key| key.get_string(NAME)) {
        Ok(value) => Ok(value.eq_ignore_ascii_case(&command()?)),
        // HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)，首次使用时可能没有 Run 键。
        Err(e) if e.code().0 as u32 == 0x80070002 => Ok(false),
        Err(e) => Err(e).context("无法读取开机自启动设置"),
    }
}

pub fn set(enabled: bool) -> Result<()> {
    let key = CURRENT_USER.create(RUN).context("无法访问开机自启动设置")?;
    if enabled {
        let cmd = command()?;
        ensure!(
            cmd.encode_utf16().count() <= 260,
            "安装路径过长，无法设置开机自启动"
        );
        key.set_string(NAME, cmd).context("无法启用开机自启动")
    } else {
        key.remove_value(NAME).context("无法关闭开机自启动")
    }
}

#[test]
fn startup_uses_quoted_path_without_show() {
    assert_eq!(
        command().unwrap(),
        format!("\"{}\"", std::env::current_exe().unwrap().display())
    );
}
