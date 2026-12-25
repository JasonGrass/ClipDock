use super::wide;
use crate::history::{Clip, Content};
use anyhow::{Result, bail, ensure};
use image::{DynamicImage, ImageDecoder, ImageFormat, codecs::bmp::BmpDecoder};
use std::{io::Cursor, path::Path, ptr, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::*,
    System::{DataExchange::*, Memory::*, Ole::*},
    UI::Shell::DragQueryFileW,
};

const MAX_BYTES: usize = 256 * 1024 * 1024;
struct Clipboard;
impl Clipboard {
    fn open(owner: HWND) -> Result<Self> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Self);
            }
            thread::sleep(Duration::from_millis(8));
        }
        bail!("剪贴板正被占用，请重试")
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

fn format(name: &str) -> Result<u32> {
    let id = unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) };
    ensure!(id != 0, "注册剪贴板格式失败");
    Ok(id)
}
fn available(fmt: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(fmt) != 0 }
}

// 在剪贴板关闭之前复制数据。全局句柄仍由系统持有。
fn bytes(fmt: u32) -> Result<Vec<u8>> {
    unsafe {
        let h = GetClipboardData(fmt);
        ensure!(!h.is_null(), "无法读取剪贴板");
        let len = GlobalSize(h);
        ensure!((1..=MAX_BYTES).contains(&len), "剪贴板数据长度异常");
        let p = GlobalLock(h);
        ensure!(!p.is_null(), "剪贴板数据不可用");
        let data = std::slice::from_raw_parts(p.cast(), len).to_vec();
        GlobalUnlock(h);
        Ok(data)
    }
}
fn denied(name: &str) -> Result<bool> {
    let fmt = format(name)?;
    Ok(available(fmt) && bytes(fmt)?.get(..4) != Some(&1u32.to_le_bytes()))
}

fn decode_image(data: &[u8], png: bool) -> Result<Content> {
    let img = if png {
        let decoder = image::codecs::png::PngDecoder::new(Cursor::new(data))?;
        ensure!(decoder.total_bytes() <= MAX_BYTES as u64, "图片尺寸过大");
        DynamicImage::from_decoder(decoder)?
    } else {
        let decoder = BmpDecoder::new_without_file_header(Cursor::new(data))?;
        ensure!(decoder.total_bytes() <= MAX_BYTES as u64, "位图尺寸过大");
        DynamicImage::from_decoder(decoder)?
    };
    let size = format!("{} × {}", img.width(), img.height());
    let mut thumb = Cursor::new(Vec::new());
    img.thumbnail(88, 88)
        .write_to(&mut thumb, ImageFormat::Png)?;
    let mut output = Cursor::new(Vec::new());
    img.write_to(&mut output, ImageFormat::Png)?;
    Ok(Content::Image {
        png: output.into_inner(),
        thumb: thumb.into_inner(),
        size,
    })
}

fn file_list() -> Result<Vec<String>> {
    unsafe {
        let drop = GetClipboardData(CF_HDROP.into());
        ensure!(!drop.is_null(), "文件列表为空");
        let n = DragQueryFileW(drop, u32::MAX, ptr::null_mut(), 0);
        ensure!((1..=65535).contains(&n), "文件数量异常");
        let mut files = Vec::new();
        let mut total = 0usize;
        for i in 0..n {
            let len = DragQueryFileW(drop, i, ptr::null_mut(), 0);
            total += len as usize;
            ensure!(
                (1..=32767).contains(&len) && total <= MAX_BYTES / 2,
                "文件路径长度异常"
            );
            let mut buf = vec![0; len as usize + 1];
            ensure!(
                DragQueryFileW(drop, i, buf.as_mut_ptr(), len + 1) == len,
                "文件路径读取失败"
            );
            files.push(String::from_utf16(&buf[..len as usize])?);
        }
        Ok(files)
    }
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn capture(owner: isize, seq: u32) -> Result<Option<Clip>> {
    let guard = Clipboard::open(ptr::null_mut())?;
    // 只跳过本进程的回写。外部再次复制完全相同的数据仍应出现在首页。
    if sequence() != seq
        || unsafe { GetClipboardOwner() as isize } == owner
        || available(format("ExcludeClipboardContentFromMonitorProcessing")?)
        || denied("CanIncludeInClipboardHistory")?
    {
        return Ok(None);
    }
    let private = denied("CanUploadToCloudClipboard")?;
    let png = format("PNG")?;
    let content = if available(CF_HDROP.into()) {
        Content::Files(file_list()?)
    } else if let Some(fmt) = [png, CF_DIBV5.into(), CF_DIB.into()]
        .into_iter()
        .find(|&f| available(f))
    {
        let raw = bytes(fmt)?;
        drop(guard);
        decode_image(&raw, fmt == png)?
    } else if available(CF_UNICODETEXT.into()) {
        let data = bytes(CF_UNICODETEXT.into())?;
        drop(guard);
        let words = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&x| u16::from_le_bytes(x))
            .take_while(|&x| x != 0)
            .collect::<Vec<_>>();
        if words.is_empty() {
            return Ok(None);
        }
        Content::Text(String::from_utf16(&words)?)
    } else {
        return Ok(None);
    };
    Ok(Some(Clip { content, private }))
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn drop_files(paths: &[String]) -> Vec<u8> {
    // DROPFILES + 双 NUL 结尾的 UTF-16 路径列表，不携带剪切标志。
    let mut out = vec![0; 20];
    out[0] = 20;
    out[16] = 1;
    for path in paths {
        out.extend(utf16(path))
    }
    out.extend([0, 0]);
    out
}

fn dib(png: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory_with_format(png, ImageFormat::Png)?.into_rgba8();
    let mut data = vec![0; 40];
    data[0] = 40;
    data[4..8].copy_from_slice(&img.width().to_le_bytes());
    data[8..12].copy_from_slice(&img.height().to_le_bytes());
    data[12] = 1;
    data[14] = 32;
    data.reserve(img.as_raw().len());
    for row in img.as_raw().chunks_exact(img.width() as usize * 4).rev() {
        for c in row.as_chunks::<4>().0 {
            data.extend([c[2], c[1], c[0], c[3]])
        }
    }
    Ok(data)
}

struct Block(HGLOBAL);
impl Block {
    fn new(data: &[u8]) -> Result<Self> {
        unsafe {
            let block = Self(GlobalAlloc(GMEM_MOVEABLE, data.len()));
            ensure!(!block.0.is_null(), "分配剪贴板内存失败");
            let p = GlobalLock(block.0);
            ensure!(!p.is_null(), "锁定剪贴板内存失败");
            ptr::copy_nonoverlapping(data.as_ptr(), p.cast(), data.len());
            GlobalUnlock(block.0);
            Ok(block)
        }
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        unsafe {
            GlobalFree(self.0);
        }
    }
}

// 先准备好所有格式和内存再清空系统剪贴板，路径失效时保留现有内容。
pub fn write(owner: HWND, clip: Clip) -> Result<u32> {
    let mut blocks = Vec::new();
    if clip.private {
        blocks.push((format("CanUploadToCloudClipboard")?, Block::new(&[0; 4])?))
    }
    match clip.content {
        Content::Text(text) => blocks.push((CF_UNICODETEXT.into(), Block::new(&utf16(&text))?)),
        Content::Files(paths) => {
            ensure!(
                !paths.is_empty()
                    && paths
                        .iter()
                        .all(|p| Path::new(p).is_absolute() && Path::new(p).exists()),
                "原文件或文件夹已失效"
            );
            blocks.push((CF_HDROP.into(), Block::new(&drop_files(&paths))?));
            blocks.push((
                CF_UNICODETEXT.into(),
                Block::new(&utf16(&paths.join("\r\n")))?,
            ));
        }
        Content::Image { png, .. } => {
            blocks.push((format("PNG")?, Block::new(&png)?));
            blocks.push((CF_DIB.into(), Block::new(&dib(&png)?)?));
        }
    }
    let guard = Clipboard::open(owner)?;
    unsafe {
        ensure!(EmptyClipboard() != 0, "清空剪贴板失败");
        for (fmt, block) in blocks {
            ensure!(!SetClipboardData(fmt, block.0).is_null(), "写入剪贴板失败");
            std::mem::forget(block); // 交给 Windows 释放。
        }
    }
    drop(guard);
    let seq = sequence();
    ensure!(
        unsafe { GetClipboardOwner() } == owner,
        "剪贴板已被其他应用更新"
    );
    Ok(seq)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_list_is_wide_and_double_terminated() {
        let data = drop_files(&[r"C:\目录".into(), r"D:\a.txt".into()]);
        assert_eq!(&data[20..], utf16("C:\\目录\0D:\\a.txt\0"));
        assert_eq!((data[0], data[16]), (20, 1));
    }
    #[test]
    fn bitmap_round_trip_keeps_orientation_and_channels() {
        let mut img = image::RgbaImage::new(2, 2);
        img.put_pixel(0, 1, image::Rgba([10, 20, 30, 255]));
        let mut buf = Cursor::new(vec![]);
        img.write_to(&mut buf, ImageFormat::Png).unwrap();
        let Content::Image { png, .. } = decode_image(&dib(buf.get_ref()).unwrap(), false).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            image::load_from_memory(&png)
                .unwrap()
                .into_rgba8()
                .get_pixel(0, 1)
                .0,
            [10, 20, 30, 255]
        );
    }
}
