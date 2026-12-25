use crate::history::*;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Store {
    db: Connection,
    images: PathBuf,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        let images = root.join("images");
        fs::create_dir_all(&images)?;
        let db = Connection::open(root.join("history.sqlite3"))?;
        db.execute_batch(include_str!("schema.sql"))?;
        if !db.column_exists(None, "entries", "notes")? {
            db.execute(
                "ALTER TABLE entries ADD COLUMN notes TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }
        // 上次异常退出可能遗留未提交的图片，只回收由本程序按数字编号创建的文件。
        for entry in fs::read_dir(&images)? {
            let path = entry?.path();
            if path.extension().is_some_and(|x| x == "png")
                && let Some(id) = path
                    .file_stem()
                    .and_then(|x| x.to_str()?.parse::<i64>().ok())
                && !db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM clips WHERE id=? AND bytes>0)",
                    [id],
                    |r| r.get::<_, bool>(0),
                )?
            {
                fs::remove_file(path)?;
            }
        }
        Ok(Self { db, images })
    }
    pub fn settings(&self) -> Result<Settings> {
        Ok(self.db.query_row(
            "SELECT max_items,image_mb,arrows,pages,paused FROM settings",
            [],
            |r| {
                Ok(Settings {
                    limit: r.get(0)?,
                    image_mb: r.get(1)?,
                    arrows: r.get(2)?,
                    pages: r.get(3)?,
                    paused: r.get(4)?,
                })
            },
        )?)
    }
    pub fn configure(&mut self, s: &Settings) -> Result<()> {
        ensure!(
            (1..=99999).contains(&s.limit) && (1..=99999).contains(&s.image_mb),
            "上限应为 1 到 99999"
        );
        let tx = self.db.transaction()?;
        tx.execute(
            "UPDATE settings SET max_items=?,image_mb=?,arrows=?,pages=?,paused=?",
            params![s.limit, s.image_mb, s.arrows, s.pages, s.paused],
        )?;
        trim(&tx, s)?;
        finish(tx, &self.images)
    }
    pub fn tabs(&self) -> Result<Vec<Tab>> {
        // 旧库和新建标签没有排序记录，按创建顺序排在已排序的标签后面。
        let mut stmt = self.db.prepare(
            "SELECT id,name,recent FROM tabs LEFT JOIN tab_order ON tab=id
             ORDER BY id<>0, pos IS NULL, pos, id",
        )?;
        Ok(stmt
            .query_map([], |r| {
                Ok(Tab {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    recent: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn add_tab(&self, name: &str) -> Result<i64> {
        let name = tab_name(name)?;
        ensure!(
            self.db
                .execute("INSERT OR IGNORE INTO tabs(name) VALUES(?)", [name])?
                == 1,
            "标签页已存在"
        );
        Ok(self.db.last_insert_rowid())
    }
    pub fn rename_tab(&self, tab: i64, name: &str) -> Result<()> {
        ensure!(tab != HOME, "不能重命名最近标签页");
        let name = tab_name(name)?;
        ensure!(
            self.db.execute(
                "UPDATE OR IGNORE tabs SET name=? WHERE id=? AND id<>0",
                params![name, tab]
            )? == 1,
            "标签页名称重复或标签页已删除"
        );
        Ok(())
    }

    pub fn tab_size(&self, tab: i64) -> Result<usize> {
        Ok(self
            .db
            .query_row("SELECT COUNT(*) FROM entries WHERE tab=?", [tab], |r| {
                r.get(0)
            })?)
    }

    pub fn delete_tab(&mut self, tab: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        ensure!(
            tx.execute("DELETE FROM tabs WHERE id=? AND id<>0", [tab])? == 1,
            "只能删除现有的自定义标签页"
        );
        finish(tx, &self.images)
    }

    pub fn reorder_tab(&mut self, tab: i64, target: i64) -> Result<()> {
        let mut ids: Vec<_> = self
            .tabs()?
            .into_iter()
            .map(|t| t.id)
            .filter(|&id| id != HOME)
            .collect();
        move_to_position(&mut ids, tab, target)?;
        let tx = self.db.transaction()?;
        for (pos, id) in ids.into_iter().enumerate() {
            tx.execute(
                "INSERT OR REPLACE INTO tab_order(tab,pos) VALUES(?,?)",
                params![id, pos],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn set_recent(&self, tab: i64, recent: bool) -> Result<()> {
        ensure!(
            self.db.execute(
                "UPDATE tabs SET recent=? WHERE id=? AND id<>0",
                params![recent, tab]
            )? == 1,
            "请选择自定义标签页"
        );
        Ok(())
    }
    pub fn items(&self, tab: i64) -> Result<Vec<Item>> {
        let mut stmt=self.db.prepare("SELECT c.id,c.title,c.kind,unixepoch()-e.added,c.thumb,e.notes FROM entries e
            JOIN clips c ON e.clip=c.id JOIN tabs t ON t.id=e.tab WHERE e.tab=?
            ORDER BY CASE WHEN t.recent THEN e.used ELSE 0 END DESC, CASE WHEN e.tab=0 THEN -e.pos ELSE e.pos END")?;
        Ok(stmt
            .query_map([tab], |r| {
                Ok(Item {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    kind: r.get(2)?,
                    age: r.get(3)?,
                    thumb: r.get(4)?,
                    notes: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    // 自动收录没有目标标签参数。重复复制只更新首页位置，不改自定义页的排序信息。
    pub fn capture(&mut self, clip: Clip) -> Result<()> {
        let settings = self.settings()?;
        if settings.paused {
            return Ok(());
        }
        if let Content::Files(files) = &clip.content {
            ensure!(!files.is_empty(), "文件列表为空");
        }
        if matches!(&clip.content, Content::Image { png, .. } if png.len() > settings.image_mb * 1_000_000)
        {
            return Ok(());
        }
        let tx = self.db.transaction()?;
        let id = save_clip(&tx, &self.images, clip)?;
        tx.execute("INSERT OR REPLACE INTO entries(tab,clip,pos) SELECT 0,?,COALESCE(MAX(pos),0)+1 FROM entries WHERE tab=0",[id])?;
        trim(&tx, &settings)?;
        finish(tx, &self.images)
    }
    pub fn set_notes(&self, tab: i64, id: i64, notes: &str) -> Result<()> {
        ensure!(tab != HOME, "只能为自定义页的条目添加备注");
        let notes = normalize_notes(notes)?;
        ensure!(
            self.db.execute(
                "UPDATE entries SET notes=? WHERE tab=? AND clip=?",
                params![notes, tab, id],
            )? == 1,
            "条目已移除"
        );
        Ok(())
    }

    // 相同内容可能被多页共用，只替换本页的引用，保留手动位置和粘贴时间。
    pub fn edit_text(&mut self, tab: i64, id: i64, text: String) -> Result<i64> {
        ensure!(tab != HOME, "最近记录仅可预览");
        ensure!(
            !text.is_empty() && !text.contains('\0'),
            "文本不能为空或含空字符"
        );
        let tx = self.db.transaction()?;
        let private = tx
            .query_row(
                "SELECT private FROM clips JOIN entries ON clip=id
                 WHERE tab=? AND id=? AND kind IN ('纯文本','链接')",
                [tab, id],
                |r| r.get(0),
            )
            .optional()?
            .context("请选择当前页中的文本")?;
        let next = save_clip(
            &tx,
            &self.images,
            Clip {
                private,
                content: Content::Text(text),
            },
        )?;
        ensure!(
            tx.execute(
                "UPDATE OR IGNORE entries SET clip=? WHERE tab=? AND clip=?",
                [next, tab, id]
            )? == 1,
            "当前标签页已有相同文本"
        );
        finish(tx, &self.images)?;
        Ok(next)
    }

    pub fn image_path(&self, id: i64) -> PathBuf {
        self.images.join(format!("{id}.png"))
    }

    pub fn read(&self, id: i64) -> Result<Clip> {
        let (kind, payload, private): (String, String, bool) = self.db.query_row(
            "SELECT kind,payload,private FROM clips WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let content = match kind.as_str() {
            "图片" => Content::Image {
                png: fs::read(self.image_path(id))?,
                thumb: vec![],
                size: String::new(),
            },
            "文件" | "文件夹" | "多个项目" => {
                Content::Files(payload.split('\0').map(str::to_owned).collect())
            }
            _ => Content::Text(payload),
        };
        Ok(Clip { content, private })
    }

    pub fn move_clip(&mut self, id: i64, from: i64, to: i64) -> Result<()> {
        ensure!(to != HOME && from != to, "请选择其他自定义标签页");
        let tx = self.db.transaction()?;
        let notes: String = tx
            .query_row(
                "DELETE FROM entries WHERE tab=? AND clip=? RETURNING notes",
                [from, id],
                |r| r.get(0),
            )
            .optional()?
            .context("条目已移除")?;
        let added = tx.execute(
            "INSERT OR IGNORE INTO entries(tab,clip,pos,notes)
             SELECT ?,?,COALESCE(MAX(pos),0)+1,? FROM entries WHERE tab=?",
            params![to, id, notes, to],
        )?;
        if added == 0 && !notes.is_empty() {
            let existing: String = tx.query_row(
                "SELECT notes FROM entries WHERE tab=? AND clip=?",
                [to, id],
                |r| r.get(0),
            )?;
            let merged = normalize_notes(&format!("{existing}\n{notes}"))?;
            tx.execute(
                "UPDATE entries SET notes=? WHERE tab=? AND clip=?",
                params![merged, to, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn reorder(&mut self, tab: i64, id: i64, target: i64) -> Result<()> {
        ensure!(
            tab != HOME
                && !self
                    .db
                    .query_row("SELECT recent FROM tabs WHERE id=?", [tab], |r| r
                        .get::<_, bool>(0))?,
            "仅固定排序支持拖动"
        );
        let mut ids: Vec<i64> = self
            .db
            .prepare("SELECT clip FROM entries WHERE tab=? ORDER BY pos")?
            .query_map([tab], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        move_to_position(&mut ids, id, target)?;
        let tx = self.db.transaction()?;
        for (pos, item) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE entries SET pos=? WHERE tab=? AND clip=?",
                params![pos + 1, tab, item],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn pasted(&self, tab: i64, id: i64) -> Result<()> {
        if tab != HOME {
            self.db.execute("UPDATE entries SET used=(SELECT MAX(used)+1 FROM entries WHERE tab=?) WHERE tab=? AND clip=?",[tab,tab,id])?;
        }
        Ok(())
    }
    pub fn remove(&mut self, tab: i64, id: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM entries WHERE tab=? AND clip=?", [tab, id])?;
        finish(tx, &self.images)
    }
    pub fn clear_home(&mut self) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM entries WHERE tab=0", [])?;
        finish(tx, &self.images)
    }
}

fn normalize_notes(notes: &str) -> Result<String> {
    let mut seen = std::collections::HashSet::new();
    let mut lines = Vec::new();
    for line in notes.lines().map(str::trim).filter(|s| !s.is_empty()) {
        ensure!(line.chars().count() <= 24, "每条备注最多 24 个字符");
        ensure!(!line.contains(char::is_control), "备注不能包含控制字符");
        if seen.insert(line) {
            lines.push(line);
        }
    }
    Ok(lines.join("\n"))
}

fn tab_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(
        !name.is_empty() && name.chars().count() <= 24,
        "请输入 1 到 24 个字符"
    );
    Ok(name)
}

fn move_to_position(ids: &mut Vec<i64>, id: i64, target: i64) -> Result<()> {
    let index = |item| {
        ids.iter()
            .position(|v| *v == item)
            .context("找不到可移动的项目")
    };
    let (from, to) = (index(id)?, index(target)?);
    ids.remove(from);
    ids.insert(to, id);
    Ok(())
}

fn save_clip(tx: &Transaction, images: &Path, clip: Clip) -> Result<i64> {
    let (title, kind) = preview(&clip.content);
    let (tag, payload, png, thumb) = match clip.content {
        Content::Text(text) => (0, text, vec![], None),
        Content::Files(paths) => (1, paths.join("\0"), vec![], None),
        Content::Image { png, thumb, .. } => (2, String::new(), png, Some(thumb)),
    };
    let digest = Sha256::new()
        .chain_update([tag])
        .chain_update(payload.as_bytes())
        .chain_update(&png)
        .finalize();
    let id: i64 = tx.query_row(
        "INSERT INTO clips(digest,kind,title,payload,bytes,thumb,private) VALUES(?,?,?,?,?,?,?)
            ON CONFLICT(digest) DO UPDATE SET private=MAX(private,excluded.private) RETURNING id",
        params![
            &digest[..],
            kind,
            title,
            payload,
            png.len(),
            thumb,
            clip.private
        ],
        |r| r.get(0),
    )?;
    if !png.is_empty() {
        let path = images.join(format!("{id}.png"));
        if !path.exists() {
            let temp = path.with_extension("tmp");
            fs::write(&temp, png)?;
            fs::rename(temp, path)?;
        }
    }
    Ok(id)
}

fn trim(tx: &Transaction, settings: &Settings) -> Result<()> {
    tx.execute("DELETE FROM entries WHERE tab=0 AND clip IN (SELECT clip FROM entries WHERE tab=0 ORDER BY pos DESC LIMIT -1 OFFSET ?)",[settings.limit])?;
    tx.execute(
        "DELETE FROM entries WHERE tab=0 AND clip IN (
        SELECT clip FROM (SELECT clip, SUM(bytes) OVER(ORDER BY pos DESC) AS total
        FROM entries JOIN clips ON clip=id WHERE tab=0 AND bytes>0) WHERE total>?)",
        [settings.image_mb * 1_000_000],
    )?;
    Ok(())
}

// 数据库提交失败时不删除文件，仍在任何标签页中的图片也不会被回收。
fn finish(tx: Transaction, images: &Path) -> Result<()> {
    let files:Vec<i64>=tx.prepare("DELETE FROM clips WHERE id NOT IN (SELECT clip FROM entries) RETURNING CASE WHEN bytes>0 THEN id ELSE 0 END")?
        .query_map([],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?;
    tx.commit()?;
    for id in files.into_iter().filter(|id| *id > 0) {
        let path = images.join(format!("{id}.png"));
        if path.exists() {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
