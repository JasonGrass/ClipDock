use std::path::Path;

pub const HOME: i64 = 0;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub limit: usize,
    pub image_mb: usize,
    pub arrows: bool,
    pub pages: bool,
    pub paused: bool,
}

#[derive(Debug)]
pub struct Tab {
    pub id: i64,
    pub name: String,
    pub recent: bool,
}

#[derive(Debug)]
pub enum Content {
    Text(String),
    Files(Vec<String>),
    Image {
        png: Vec<u8>,
        thumb: Vec<u8>,
        size: String,
    },
}

#[derive(Debug)]
pub struct Clip {
    pub content: Content,
    pub private: bool,
}

#[derive(Debug)]
pub struct Item {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub notes: String,
    pub age: i64,
    pub thumb: Option<Vec<u8>>,
}

impl Item {
    pub fn is_text(&self) -> bool {
        matches!(self.kind.as_str(), "纯文本" | "链接")
    }

    pub fn preview_label(&self) -> &'static str {
        match self.kind.as_str() {
            "图片" => "预览图片",
            "文件" | "文件夹" | "多个项目" => "预览路径",
            _ => "预览全文",
        }
    }
}

// 列表只加载摘要，预览、编辑和粘贴时再读取完整内容。
pub fn preview(content: &Content) -> (String, &'static str) {
    match content {
        Content::Text(text) => {
            let title = text
                .chars()
                .take(200)
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let label = if title.starts_with("https://") || title.starts_with("http://") {
                "链接"
            } else {
                "纯文本"
            };
            (
                if title.is_empty() {
                    "空白文本".into()
                } else {
                    title
                },
                label,
            )
        }
        Content::Files(files) => {
            let path = Path::new(&files[0]);
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&files[0]);
            if files.len() > 1 {
                (format!("{} 等 {} 项", name, files.len()), "多个项目")
            } else {
                (
                    name.to_owned(),
                    if path.is_dir() { "文件夹" } else { "文件" },
                )
            }
        }
        Content::Image { size, .. } => (size.clone(), "图片"),
    }
}

impl Settings {
    pub fn step(&self, key: &str) -> Option<isize> {
        match key {
            "left" if self.arrows => Some(-1),
            "right" if self.arrows => Some(1),
            "pageup" if self.pages => Some(-1),
            "pagedown" if self.pages => Some(1),
            _ => None,
        }
    }
}
