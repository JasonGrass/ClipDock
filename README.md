# ClipDock

[![GitHub Release](https://img.shields.io/github/v/release/JasonGrass/ClipDock?label=Release&color=2563eb)](https://github.com/JasonGrass/ClipDock/releases)
![Windows x64](https://img.shields.io/badge/Windows-x64-0078D4)
[![License GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-16835d)](LICENSE)

**用 `Win + V` 找回刚复制的内容，把常用内容拖进标签页。** 

ClipDock 是一个用 Rust 和 GPUI 开发的 Windows 剪贴板工具。它常驻系统托盘，历史记录保存在本机。

[下载发行版](https://github.com/JasonGrass/ClipDock/releases) · [从源码构建](#从源码构建) 

<p align="center">
  <img src="docs/screenshots/history.png" width="47%" alt="ClipDock 最近记录，包含文本、链接、文件、图片和文件夹">
  <img src="docs/screenshots/settings.png" width="47%" alt="ClipDock 设置，可调整开机自启动、暂停记录、切页按键和历史上限">
</p>

## 快速开始

1. 从 [Releases](https://github.com/JasonGrass/ClipDock/releases) 下载 `ClipDock-<版本>-x64-Setup.exe` 并安装。
2. 按 `Win + V` 打开面板，用上下键选中记录，按 `Enter` 粘贴。
3. 点击标签栏的 **＋** 新建“常用回复”，把一条记录拖进去。下次按 `Win + V` 后，用右方向键切到该页即可复用。

运行期间，ClipDock 接管 `Win + V`。从托盘退出后，快捷键交还给 Windows。需要登录后自动运行时，在设置里开启“开机自启动”并保存。

## 整理剪贴板

- **“最近”固定在最左侧。** 无论停在哪个标签页，新复制的内容都只进入“最近”。记录移到自定义页后会从“最近”消失，再次复制相同内容时会重新出现。
- **自定义标签页只收录手动移入的条目。** 右键标签页可重命名或删除，左右拖动可排序。删除前会提示记录数量，确认后只移除该页及其记录，其他页和磁盘上的原始文件保留。
- **给常用条目加备注。** 在自定义页右键条目，选择“添加备注”，每行写一条，每条最多 24 个字符。按 `Ctrl + S` 保存后，备注显示在内容类型右侧。超过三条时，选择“编辑备注”可查看全部。备注随条目移动，复制或粘贴时只传递原内容。
- **每个自定义页可单独选择排序方式。** 选择“固定排序”后，拖动条目即可调整顺序。选择“最近使用”后，只有双击或按回车成功发送粘贴快捷键才会将条目置顶。切回“固定排序”可恢复手动顺序。
- **标签太多时，用滚轮左右浏览。** 在标签栏向下滚动查看右侧标签，向上滚动查看左侧标签。拖动标签页或条目时，停在标签栏边缘可连续滚动，移回中间即停止。

| 内容 | 预览与编辑 |
| --- | --- |
| 纯文本、链接 | 预览全文。自定义页支持编辑，保存只更新当前页的条目，保留原排序 |
| 截图、静态图片 | 点击图片切换放大和适应窗口，也可缩放、滚动或用默认应用打开 PNG |
| 文件、文件夹 | 支持多选，逐项查看、复制绝对路径或打开原文件。只保存路径，原文件移走后无法从历史中恢复 |

从资源管理器复制图片文件时保存文件路径。截图或直接复制图像时保存图像内容。打开文件会执行 Windows 默认操作，请谨慎打开可执行文件。

## 快捷键

| 按键 | 操作 |
| --- | --- |
| `Win + V` | 在输入光标或鼠标附近打开面板，再按一次收起 |
| `↑` / `↓` | 选择上一条或下一条记录 |
| `←` / `→`、`PageUp` / `PageDown` | 循环切换标签页，两组按键可在设置中独立关闭 |
| `Enter` | 粘贴到原窗口，也可双击条目 |
| `Ctrl + C` | 只复制，保留当前排序 |
| `Space` | 预览所选条目 |
| `Ctrl + E` / `Ctrl + S` | 编辑自定义页的文本或链接 / 保存修改 |
| `Esc` | 返回上一级或收起面板，放弃未保存的编辑前会提示确认 |

鼠标悬停在条目上即可直接点击预览或编辑图标。拖动标题栏可移动面板。

## 数据与隐私

> [!IMPORTANT]
> 历史数据库和图片以未加密的形式保存在本机。复制密码、验证码等敏感内容前，建议在标题栏或托盘菜单暂停记录。暂停 ClipDock 不会关闭 Windows 自带的剪贴板历史或同步。

- 默认数据目录为 `%LOCALAPPDATA%\ClipDock`。`history.sqlite3` 保存记录、标签页和设置，`images\` 保存图片原图。卸载后保留数据目录。
- “最近”默认保留 500 条记录，图片容量上限为 500 MB。两项均可调整，任一超限时优先移除旧记录。清空首页或自动清理不会移除自定义页中的记录。
- ClipDock 跳过明确标记为排除历史的内容，回写剪贴板时保留禁止云同步的标记。应用未标记的敏感内容仍可能被记录。
- 单次读取及图像解码上限为 256 MiB。剪贴板长时间被占用或被快速连续覆盖时，部分内容可能无法收录。

## 常见问题

<details>
<summary>为什么选中记录后没有自动粘贴？</summary>

请在目标窗口中按 `Win + V` 唤起面板。通过托盘或开始菜单打开时，没有确定的粘贴目标。目标窗口已关闭、权限不同、前台焦点未恢复或剪贴板再次变化时，自动粘贴可能失败。请确认剪贴板内容后手动粘贴。部分终端使用其他粘贴快捷键。

如果 `Win + V` 没有响应，可先从托盘退出再重新启动，并检查其他快捷键工具是否占用了同一组合键。

</details>

## 从源码构建

在 Windows x64 上安装 Rust stable（`x86_64-pc-windows-msvc`）、Visual Studio 的“使用 C++ 的桌面开发”工作负载和 Windows SDK。首次构建需要联网下载依赖。

```powershell
git clone https://github.com/JasonGrass/ClipDock.git
cd ClipDock
cargo run --locked -- --show
```

### 生成安装包

安装 Inno Setup 7（含简体中文语言文件）和 Visual Studio 的 x64 VC 运行库可再发行文件。双击 [`build\package.cmd`](build/package.cmd)，或在项目根目录运行以下命令。

```powershell
.\build\package.ps1
```

脚本读取 `Cargo.toml` 中的版本号，构建 Release 并生成 `dist\ClipDock-<版本>-x64-Setup.exe`。安装包包含 VC 运行库和许可证文本，未做代码签名。

### 参与开发

界面代码位于 [src/ui](src/ui)，Windows 集成位于 [src/platform/windows](src/platform/windows)，历史规则和 SQLite 存储分别位于 [src/history](src/history) 和 [src/storage](src/storage)。

提交改动前可运行以下检查。反馈问题时请提供 Windows 版本、ClipDock 版本和复现步骤，并隐去截图中的敏感内容。

```powershell
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```
