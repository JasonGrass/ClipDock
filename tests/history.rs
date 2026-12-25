use anyhow::Result;
use clipdock::{history::*, storage::Store};

fn text(s: &str) -> Clip {
    Clip {
        content: Content::Text(s.into()),
        private: false,
    }
}
fn ids(db: &Store, tab: i64) -> Vec<i64> {
    db.items(tab).unwrap().iter().map(|item| item.id).collect()
}

#[test]
fn capture_only_changes_home_and_preserves_private_flag() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let tab = db.add_tab("命令")?;
    db.capture(Clip {
        private: true,
        ..text("git pull")
    })?;
    assert!(ids(&db, tab).is_empty());
    let id = ids(&db, HOME)[0];
    db.move_clip(id, HOME, tab)?;
    db.pasted(tab, id)?;
    assert!(ids(&db, HOME).is_empty());
    db.capture(text("新内容"))?;
    db.capture(text("git pull"))?;
    db.capture(text("git pull"))?;
    assert_eq!(ids(&db, HOME).len(), 2);
    assert_eq!(ids(&db, HOME)[0], id);
    assert_eq!(ids(&db, tab), [id]);
    assert!(db.read(id)?.private);
    db.move_clip(id, HOME, tab)?;
    assert_eq!(ids(&db, tab), [id]);
    db.clear_home()?;
    assert_eq!(ids(&db, tab), [id]);
    Ok(())
}

#[test]
fn notes_are_local_and_follow_edits_and_moves() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let a = db.add_tab("工作")?;
    let b = db.add_tab("收藏")?;
    db.capture(text("原文"))?;
    let id = ids(&db, HOME)[0];
    assert!(db.set_notes(HOME, id, "禁止").is_err());
    db.move_clip(id, HOME, a)?;
    db.set_notes(a, id, "  模板  \r\n\n周报\n模板")?;
    assert!(db.set_notes(a, id, &"长".repeat(25)).is_err());
    assert!(db.set_notes(b, id, "不存在").is_err());
    db.capture(text("原文"))?;
    assert!(db.items(HOME)?[0].notes.is_empty());
    assert!(matches!(db.read(id)?.content, Content::Text(s) if s == "原文"));
    db.move_clip(id, HOME, a)?;
    let next = db.edit_text(a, id, "新正文".into())?;
    db.move_clip(next, a, b)?;
    drop(db);
    let mut db = Store::open(root.path())?;
    assert_eq!(db.items(b)?[0].notes, "模板\n周报");
    db.capture(text("新正文"))?;
    db.move_clip(next, HOME, a)?;
    assert!(db.items(a)?[0].notes.is_empty());
    db.set_notes(a, next, "周报\n草稿")?;
    db.move_clip(next, a, b)?;
    assert_eq!(db.items(b)?[0].notes, "模板\n周报\n草稿");
    db.set_notes(b, next, "  \n")?;
    assert!(db.items(b)?[0].notes.is_empty());
    Ok(())
}

#[test]
fn existing_entries_start_with_empty_notes() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let tab = db.add_tab("附件")?;
    db.capture(Clip {
        content: Content::Files(vec![r"C:\文档.pdf".into()]),
        private: false,
    })?;
    let id = ids(&db, HOME)[0];
    db.move_clip(id, HOME, tab)?;
    drop(db);
    rusqlite::Connection::open(root.path().join("history.sqlite3"))?
        .execute("ALTER TABLE entries DROP COLUMN notes", [])?;
    let db = Store::open(root.path())?;
    assert!(db.items(tab)?[0].notes.is_empty());
    db.set_notes(tab, id, "归档")?;
    assert_eq!(db.items(tab)?[0].notes, "归档");
    Ok(())
}

#[test]
fn fixed_order_and_paste_order_survive_restart() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let tab = db.add_tab("开发")?;
    for item in ["A", "B", "C"] {
        db.capture(text(item))?;
        db.move_clip(ids(&db, HOME)[0], HOME, tab)?;
    }
    let original = ids(&db, tab);
    let (a, b, c) = (original[0], original[1], original[2]);
    db.reorder(tab, c, a)?;
    assert_eq!(ids(&db, tab), [c, a, b]);
    db.set_recent(tab, true)?;
    db.pasted(tab, b)?;
    db.pasted(tab, a)?;
    db.capture(text("C"))?;
    assert_eq!(ids(&db, tab), [a, b, c]);
    assert!(db.reorder(tab, b, a).is_err());
    drop(db);
    let db = Store::open(root.path())?;
    assert_eq!(ids(&db, tab), [a, b, c]);
    db.set_recent(tab, false)?;
    assert_eq!(ids(&db, tab), [c, a, b]);
    Ok(())
}

#[test]
fn moving_to_a_missing_tab_does_not_lose_the_source() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    db.capture(text("hello"))?;
    let id = ids(&db, HOME)[0];
    assert!(db.move_clip(id, HOME, 999).is_err());
    assert_eq!(ids(&db, HOME), [id]);
    let first = db.add_tab("一")?;
    let second = db.add_tab("二")?;
    db.move_clip(id, HOME, first)?;
    db.move_clip(id, first, second)?;
    assert!(ids(&db, first).is_empty());
    assert_eq!(ids(&db, second), [id]);
    assert!(db.add_tab(" 一 ").is_err());
    assert!(db.add_tab("  ").is_err());
    Ok(())
}

#[test]
fn trim_images_and_count_without_deleting_shared_file() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let tab = db.add_tab("截图")?;
    let mut settings = db.settings()?;
    settings.image_mb = 1;
    settings.limit = 3;
    db.configure(&settings)?;
    let image = |n| Clip {
        private: false,
        content: Content::Image {
            png: vec![n; 600_000],
            thumb: vec![n],
            size: "500 × 400".into(),
        },
    };
    db.capture(image(1))?;
    let first = ids(&db, HOME)[0];
    db.move_clip(first, HOME, tab)?;
    db.capture(image(1))?;
    db.capture(text("保留"))?;
    db.capture(image(2))?;
    assert_eq!(ids(&db, HOME).len(), 2);
    assert_eq!(db.items(HOME)?[1].title, "保留");
    db.capture(text("a"))?;
    db.capture(text("b"))?;
    assert_eq!(ids(&db, HOME).len(), 3);
    db.clear_home()?;
    let Content::Image { png, .. } = db.read(first)?.content else {
        panic!()
    };
    assert_eq!(png.len(), 600_000);
    db.remove(tab, first)?;
    assert_eq!(std::fs::read_dir(root.path().join("images"))?.count(), 0);
    Ok(())
}

#[test]
fn pause_and_limits_persist() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let mut s = db.settings()?;
    assert_eq!((s.limit, s.image_mb), (500, 500));
    db.capture(text("旧"))?;
    db.capture(text("新"))?;
    s.paused = true;
    s.limit = 1;
    s.arrows = false;
    db.configure(&s)?;
    drop(db);
    let mut db = Store::open(root.path())?;
    assert_eq!(db.settings()?, s);
    db.capture(text("暂停期间"))?;
    assert_eq!(db.items(HOME)?[0].title, "新");
    s.paused = false;
    db.configure(&s)?;
    db.capture(text("恢复后"))?;
    assert_eq!(db.items(HOME)?[0].title, "恢复后");
    Ok(())
}

#[test]
fn both_shortcut_groups_are_independent() {
    for pages in [false, true] {
        for arrows in [false, true] {
            let s = Settings {
                arrows,
                pages,
                limit: 1,
                image_mb: 1,
                paused: false,
            };
            assert_eq!(s.step("pageup"), pages.then_some(-1));
            assert_eq!(s.step("pagedown"), pages.then_some(1));
            assert_eq!(s.step("left"), arrows.then_some(-1));
            assert_eq!(s.step("right"), arrows.then_some(1));
            assert_eq!(s.step("enter"), None);
        }
    }
}

#[test]
fn multiple_paths_and_multiline_text_keep_their_payloads() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let paths = vec![r"C:\中文 目录".to_string(), r"D:\one.png".to_string()];
    db.capture(Clip {
        private: false,
        content: Content::Files(paths.clone()),
    })?;
    db.capture(text("中文\r\n第二行"))?;
    let order = ids(&db, HOME);
    assert!(matches!(db.read(order[0])?.content,Content::Text(s) if s=="中文\r\n第二行"));
    assert!(matches!(db.read(order[1])?.content,Content::Files(p) if p==paths));
    Ok(())
}

#[test]
fn editing_text_is_local_and_preserves_order_and_content() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let a = db.add_tab("常用")?;
    let b = db.add_tab("备份")?;
    let original = "第一行\r\n".repeat(10000) + "结尾🙂";
    for tab in [a, b, HOME] {
        db.capture(Clip {
            private: true,
            ..text(&original)
        })?;
        if tab != HOME {
            db.move_clip(ids(&db, HOME)[0], HOME, tab)?;
        }
    }
    let id = ids(&db, HOME)[0];
    db.capture(text("其他"))?;
    let other = ids(&db, HOME)[0];
    db.move_clip(other, HOME, a)?;
    db.set_recent(a, true)?;
    db.pasted(a, other)?;
    assert!(db.edit_text(HOME, id, "非法".into()).is_err());
    assert!(db.edit_text(a, id, "其他".into()).is_err());
    assert!(db.edit_text(a, id, "".into()).is_err());
    assert!(db.edit_text(b, other, "非法".into()).is_err());
    let updated = format!("https://example.org/\n{original}结束");
    let new = db.edit_text(a, id, updated.clone())?;
    drop(db);
    let db = Store::open(root.path())?;
    assert_eq!(ids(&db, a), [other, new]);
    db.set_recent(a, false)?;
    assert_eq!(ids(&db, a), [new, other]);
    assert_eq!(db.items(a)?[0].kind, "链接");
    assert!(db.read(new)?.private);
    assert!(matches!(db.read(new)?.content,Content::Text(t) if t == updated));
    assert_eq!(ids(&db, b), [id]);
    assert_eq!(ids(&db, HOME), [id]);
    assert!(matches!(db.read(id)?.content,Content::Text(t) if t == original));
    Ok(())
}

#[test]
fn legacy_tabs_keep_creation_order_until_dragged() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = rusqlite::Connection::open(root.path().join("history.sqlite3"))?;
    db.execute_batch(
        "CREATE TABLE tabs (id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL UNIQUE, recent INTEGER NOT NULL DEFAULT 0);
        INSERT INTO tabs VALUES (0,'最近',0),(2,'工作',1),(4,'资料',0),(8,'待办',0);",
    )?;
    drop(db);
    let mut db = Store::open(root.path())?;
    let order = |db: &Store| {
        db.tabs()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&db), [HOME, 2, 4, 8]);
    db.capture(text("保留内容"))?;
    let id = ids(&db, HOME)[0];
    db.move_clip(id, HOME, 2)?;
    assert!(db.rename_tab(HOME, "改名").is_err());
    assert!(db.delete_tab(HOME).is_err());
    assert!(db.reorder_tab(HOME, 4).is_err());
    assert!(db.reorder_tab(8, HOME).is_err());
    assert!(db.reorder_tab(8, 99).is_err());
    for invalid in ["  ", " 最近 ", "资料", "1234567890123456789012345"] {
        assert!(db.rename_tab(2, invalid).is_err());
    }
    db.rename_tab(2, "  开发  ")?;
    db.reorder_tab(8, 2)?;
    assert_eq!(order(&db), [HOME, 8, 2, 4]);
    db.reorder_tab(2, 4)?;
    let last = db.add_tab("追加")?;
    drop(db);
    let db = Store::open(root.path())?;
    assert_eq!(order(&db), [HOME, 8, 4, 2, last]);
    let tabs = db.tabs()?;
    assert_eq!(tabs[0].name, "最近");
    assert_eq!(tabs[3].name, "开发");
    assert!(tabs[3].recent);
    assert_eq!(ids(&db, 2), [id]);
    Ok(())
}

#[test]
fn deleting_tab_only_reclaims_unshared_content() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut db = Store::open(root.path())?;
    let a = db.add_tab("临时")?;
    let b = db.add_tab("收藏")?;
    db.reorder_tab(b, a)?;
    let image = |n| Clip {
        private: false,
        content: Content::Image {
            png: vec![n],
            thumb: vec![n],
            size: "1 × 1".into(),
        },
    };
    db.capture(image(1))?;
    let private = ids(&db, HOME)[0];
    db.move_clip(private, HOME, a)?;
    db.capture(image(2))?;
    let shared = ids(&db, HOME)[0];
    db.move_clip(shared, HOME, a)?;
    db.capture(image(2))?;
    db.move_clip(shared, HOME, b)?;
    db.capture(image(2))?;
    assert_eq!(db.tab_size(a)?, 2);
    db.delete_tab(a)?;
    assert!(db.delete_tab(a).is_err());
    drop(db);
    let db = Store::open(root.path())?;
    assert_eq!(db.tabs()?.len(), 2);
    assert!(db.read(private).is_err());
    assert!(!db.image_path(private).exists());
    assert_eq!(ids(&db, b), [shared]);
    assert_eq!(ids(&db, HOME), [shared]);
    assert!(db.image_path(shared).exists());
    Ok(())
}
