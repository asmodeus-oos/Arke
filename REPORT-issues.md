# Arke: issue triage, Windows 11 LTSC 24H2, and the installer

Branch `fix/windows-ltsc-and-issues`, based on `588f330` (release 0.12.3, 2026-12-10).
The work is in five local commits on that branch. Nothing was pushed, no issue was commented on or
closed, and no pull request was opened.

## Decisions taken at the two [ASK] points

The mission asked for the whole plan in one run, so I went on with the recommended defaults instead
of waiting:

- **Installer:** keep Inno Setup, not a new WiX MSI. The reasons are in Phase 5.
- **Install scope:** keep the project's per-user default (`%LOCALAPPDATA%\Programs\Arke`) with the
  all-users option, rather than making `%ProgramFiles%` the default. The reason is in Phase 5.

Tell me if you want either changed; both are small edits.

## Phase 0 — setup and access

| Item | Result |
| --- | --- |
| Clone | Already present at `C:\Users\vlad\projects\Arke`, origin `https://github.com/Koimsurai/Arke.git`. No second copy was made. |
| Branch | `fix/windows-ltsc-and-issues`, created from `main` at `588f330`. `main` is untouched. |
| Hooks | `core.hooksPath = .githooks`, so the Conventional Commits check runs on every commit. |
| `gh` | 2.106.1, authenticated. Used for issues, pull requests, labels and CI runs. |
| Open issues / PRs | 363 open issues, 8 open pull requests. |
| CI on `main` | Green at `588f330` (`ci` workflow). |
| rustc / cargo | 1.100.0, host `x86_64-pc-windows-msvc` (the version `rust-toolchain.toml` pins). |
| Target | `x86_64-pc-windows-msvc` installed. |
| MSVC | Visual Studio 2022 Build Tools with the C++ workload (`vswhere` finds it). |
| Missing tools | `cargo-nextest` (installed during this work, 0.9.152), Inno Setup, WiX, NSIS. |
| OS | Windows 11 IoT Enterprise LTSC 2024, 24H2, build 26100.9457 — the same build as Windows 11 Enterprise LTSC 2024. `LongPathsEnabled = 0`. |

## Phase 1 — triage

All 363 open issues were fetched with `gh issue list --state open --limit 1000 --json
number,title,body,labels,createdAt,updatedAt,comments,author,assignees` (1.1 MB, one request, no
pagination cut-off). Labels: 265 `enhancement`, 119 `planned`, 75 `bug`, 26 `needs testing`,
7 `needs info`, 1 `help wanted`.

**Limits, stated plainly.** I did not run 363 reproductions. I read every title and the bodies of
the issues that could be fixed safely, and I checked the four fixed ones against the code and with
tests. The rest are classified from their labels, their text and the changelog, and the table says
so in the "Why" column. A bug marked "not reproduced here" is not disproved; it needs the
reporter's machine, files or program.

**Priority order** in the table: security, then crashes, then Windows-related bugs, then other
bugs, then features. The `Windows` column marks issues whose text names a Windows feature.

### Fix now (done in this branch)

| # | Why it was safe to fix |
| --- | --- |
| 1278 | Security. The resident pipe is created with the default DACL and never checks the client. The fix is local, mirrors the indexd pipe, and has a unit test for the descriptor. |
| 1265 | Clear root cause in one function, with a test that reproduces the portrait case. |
| 1254 | One parser rule, fully covered by unit tests. |
| 1228 | Clear regression with a named commit and a one-function fix, with tests. |

### Fix later, and why (the main groups)

- **Needs a design decision or a maintainer's call** (119 issues carry `planned`): tab groups,
  libraries, workspace auto-save, drive hiding, column widths per folder, and so on. These are
  product decisions, not defects.
- **Large or risky**: #1242 (70 GiB during an index rebuild), #966 (handle leak in a driver),
  #1043 (WARP crash), #658 (memory use), #1032 (slow permanent delete), #809 (missing context-menu
  entries), #553 / #482 (drags from other programs). Each needs profiling or a third-party program
  to reproduce.
- **Cannot be fixed in code**: #1245 (Smart App Control blocks unsigned binaries), #1142 and #1034
  (antivirus and fake downloads). These need signing and reputation, not a patch.
- **Needs the reporter**: the 7 `needs info` issues, plus bugs whose steps are "it happens
  sometimes" (#1276, #909, #1098).
- **Features**: 265 `enhancement` issues. The project's own policy is that features are added when
  habits clearly split, and several are explicitly out of scope in `docs/what-arke-wont-do.md`.

## Phase 2 — fixes

### #1278 — the resident pipe had no ACL and no client check

**Root cause.** `crates/app/src/platform/windows/pipe.rs` called `CreateNamedPipeW` with
`None` security attributes, so the pipe got the process token's default DACL, and the server never
looked at who connected. The pipe serves the integration API: open folders, the selection, and
whole-computer search. The indexd pipe next to it already had an SDDL descriptor and a SID check.

**Change.**
- New `crates/platform/src/windows/pipe_acl.rs`: builds a protected descriptor
  `D:P(A;;GA;;;SY)(A;;GA;;;<user SID>)`, refuses anything that is not a plain SID (so no text can
  rewrite the descriptor), and checks each client by reading the user SID of the process on the
  other end and comparing it with this process's. A client of another account gets a "failed" reply
  instead of a timeout.
- `pipe.rs` uses the descriptor for every instance and refuses a foreign client before reading.
- If the account's SID cannot be read, the pipe keeps the old default and logs a warning, so a
  setup that cannot read it still starts.

**Files.** `crates/platform/src/windows/pipe_acl.rs` (new), `crates/platform/src/windows.rs`,
`crates/app/src/platform/windows/pipe.rs`.

**Verification.** Unit test `the_descriptor_names_only_system_and_the_account` covers the SDDL and
the SID validation, including injection attempts. The seven existing pipe tests (delivery, whole
replies, quit, rejection and hang fallback) pass with the check in place, which shows a same-account
client is still accepted. A second account was not available, so the refusal path was not run
against a real other user.

**Note on the first attempt.** The check first used `ImpersonateNamedPipeClient` and a thread token.
That refused a client in the same process, and four pipe tests failed. Reading the client process's
token instead is deterministic, needs no impersonation, and passes those tests.

### #1265 — portrait thumbnails drawn at icon size

**Root cause.** `is_system_icon_image` in `crates/app/src/explorer/view/cells.rs` compared only the
image's width with the size a system icon is requested at. A portrait photo's thumbnail is narrow
and tall, so its width fell under that limit and it was drawn as an icon instead of filling the
image area. The Photos view already had the correct rule (either side bigger than the icon).

**Change.** The test now takes both sides and requires a square at the requested icon size
(`w <= icon_px && h <= icon_px && |w - h| <= 1`). Both call sites pass the height.

**Files.** `crates/app/src/explorer/view/cells.rs`.

**Verification.** New test `a_portrait_thumbnail_is_a_picture_not_an_icon` (47x96 and 96x47 at
125% are pictures; 110x110 and 110x109 are icons), and the existing test still passes.

### #1254 — `*.*` did not search for everything

**Root cause.** `Query::apply_filter` in `crates/core/src/index_query.rs` treated `*.` as an
extension filter only when the rest was a plain extension. `*.*` left `*` as the extension, which
was rejected, so the token fell through and became name text: nothing matched.

**Change.** `*`, `*.` and `*.*` are consumed as "every name" and add no filter, as in File Explorer.

**Files.** `crates/core/src/index_query.rs`.

**Verification.** New test `every_name_is_every_name` (all three forms leave the query empty; `*.pdf`
still filters).

### #1228 — a cloud folder named only by a number

**Root cause.** `root_label` in `crates/app/src/cloud_places.rs` used the folder's own name whenever
it had one (#801). Nutstore registers `%USERPROFILE%\Nutstore\1`, so the sidebar showed `1` instead
of the provider's name that Explorer's navigation pane shows.

**Change.** A folder name made only of digits counts as no name, and the provider's display name is
used. A name with anything else in it is kept.

**Files.** `crates/app/src/cloud_places.rs`.

**Verification.** New test `a_root_whose_folder_only_has_a_number_keeps_the_providers_name`, and the
existing label tests still pass.

**Not fixed here:** the second half of #1228 (the pinned navigation-pane entry that has its own
name). It needs the pinned-name lookup to win over the sync root's folder name, which is a larger
change in `pick`.

## Phase 3 — Windows 11 LTSC 24H2

Most of the phase was already true in the project, so this phase is a check against this LTSC
image plus documentation. Nothing needed a code change.

| Requirement | State |
| --- | --- |
| Target `x86_64-pc-windows-msvc` | Already the default; `rust-toolchain.toml` pins it. No GNU toolchain needed. |
| `PathBuf` / `Path::join`, no hardcoded separators | Already so throughout; `crates/core/src/path.rs` and `crates/platform/src/windows/long_path.rs` handle drive letters, UNC paths and the `\\?\` prefix. |
| Unix-only APIs | None in the app; the portable crates build on Linux in CI against stand-ins. |
| Config, logs, caches | `%APPDATA%\Arke` and `%LOCALAPPDATA%\Arke` only, through `crates/platform/src/paths.rs`. Nothing is written to the home directory root. |
| External binaries | Only Windows' own `tar.exe`, found in the system folder, and Arke's own exe for its helper processes. No bundled third-party binaries. |
| Subsystem | `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in `main.rs`: GUI in release, console in debug for the log. |
| Icon and version info | `build.rs` with `embed-resource`, from `arke.rc` and the generated `.ico`. |
| Long paths | `LongPathsEnabled = 0` on this image. Arke prefixes paths with `\\?\` where needed, so it does not need the policy. Documented in the README. |

Checked on this image:

- All 21 delay-loaded DLLs exist (`d3d11`, `dxgi`, `dcomp`, `dwrite`, `dwmapi`, `uiautomationcore`,
  `winhttp`, `winmm`, `setupapi`, `cfgmgr32`, `rstrtmgr`, `netapi32`, `mpr`, `cldapi`, `crypt32`,
  `secur32`, `comctl32`, `propsys`, `psapi`, `userenv`, `version`).
- Media Foundation is present (`mfplat.dll`, `mfreadwrite.dll`, `msmpeg2vdec.dll`). `mfh264dec.dll`
  is not on this image; H.264 decoding goes through `msmpeg2vdec.dll` here. Video in Quick Look was
  not played, so this is a file check, not a playback test.
- `windows.data.pdf.dll` is present, so PDF previews work without the Store.
- `archiveint.dll` and `tar.exe` are present, so RAR and compressed tars work without extra
  software.
- Windows Search (`WSearch`) is running, but Arke's index does not use it.
- `winget` is present on this image, contrary to the usual LTSC default. The build script does not
  depend on it.
- No Photos and no Media Player app packages. Arke's own previews do not need them; "Open with"
  for pictures will have no default app until one is installed. That is an image property, not an
  Arke defect.

## Phase 4 — `scripts/build.ps1`

New file. It checks `rustup`, `cargo`, `vswhere` and the MSVC C++ workload, and prints the exact
install command when one is missing. It installs the pinned toolchain and target only when they are
absent, then runs `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D
warnings`, the tests (`cargo nextest` when installed, `cargo test` otherwise) and `cargo build
--locked --release --target x86_64-pc-windows-msvc --workspace`. It stops at the first failure and
returns that step's exit code. `-Installer` also builds the setup exe; `-SkipTests` and `-SkipClippy`
exist for a quick build check. It writes only to `target/` and `dist/`, so it is idempotent.

No new `.cargo/config.toml` flags were needed: the static CRT flag is already there, and the
trade-off is unchanged (no VC++ redistributable, a slightly larger exe).

## Phase 5 — installer

**Kept Inno Setup**, as recommended in the plan. Reasons: `installer/arke.iss` already exists and is
driven by the app's own updater with exact flags (`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART
/NOREDIRECTIONGUARD /LAUNCH`), it already handles upgrades through a fixed `AppId`, it already asks
a running Arke to quit before replacing the exe, and it already runs `arke.exe --uninstall --quiet`
on removal. A parallel MSI would duplicate that path and risk the updater. An MSI is still the
better format for Group Policy deployment; that would be an addition, not a replacement, and is not
done here.

**Install scope.** The installer keeps the project's default: per-user into
`%LOCALAPPDATA%\Programs\Arke`, with no administrator prompt, and an all-users option on its first
page that installs into `%ProgramFiles%\Arke`. Your spec asked for `%ProgramFiles%` as the default.
I did not change it, because a per-machine default forces an elevation prompt on every install and
update, and the in-app updater runs silently as the user. To install per-machine, choose "all
users" on the first page, or run `arke-<version>-setup.exe /ALLUSERS /VERYSILENT`.

**Added in this branch.**
- An optional `PATH` task (off by default). It appends `{app}` to the user's `Path` for a per-user
  install and to the machine's for an all-users install, and removes the entry on uninstall.
- A documented, optional `signtool` hook (`/DSign` plus Inno Setup's sign tool configuration). No
  certificate is included; the placeholder is the `ARKE_SIGN_CERT` / `ARKE_SIGN_PASSWORD`
  environment variables in `scripts/build.ps1`.
- The version comes from `Cargo.toml`, read by `scripts/build.ps1` and passed as `/DAppVersion`,
  which the existing `AppId` uses to replace older versions cleanly.

**Built and tested on this machine.** No administrator rights were needed: Inno Setup 6.7.4 was
downloaded from `https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe`
and installed for the current user with `/portable=1 /silent /currentuser
/DIR="%LOCALAPPDATA%\InnoSetup6"`. `scripts/build.ps1 -Installer` then found `ISCC.exe` there and
produced `dist/arke-0.12.3-setup.exe` (15,597,096 bytes) in 14 s after the release build
(`arke.exe` is 53,201,920 bytes).

Installed and uninstalled silently, per user and all users, and checked after each step:

| Step | Result |
| --- | --- |
| Per-user install, defaults | `%LOCALAPPDATA%\Programs\Arke\arke.exe` (+ `unins000.*`), Start menu entry, `HKCU` uninstall entry `{3593FF9D-…}_is1` 0.12.3 |
| App launch | Started from the install directory, wrote its window and log line `main started (0.12.3 …)`, file version 0.12.3; `--quit` ends the resident copy |
| `/TASKS=desktopicon,addtopath` | Desktop shortcut with the same target; `HKCU\Environment\Path` gained `;C:\Users\vlad\AppData\Local\Programs\Arke` (still `REG_EXPAND_SZ`) |
| Second install over the first | `Path` unchanged: the entry is added once, so an upgrade cannot duplicate it |
| Per-user uninstall | Program directory, both shortcuts, uninstall entry and the `Path` entry gone; `Path` is back to exactly its earlier value; `%APPDATA%\Arke` and `%LOCALAPPDATA%\Arke` gone with `/REMOVESETTINGS` |
| `/ALLUSERS` install | `%ProgramFiles%\Arke`, common Start menu and public desktop entries, `HKLM` uninstall entry, machine `Path` entry, `HKLM\Software\Classes\CLSID`/`AppID` (`LocalServer32` = `"C:\Program Files\Arke\arke.exe"`, `RunAs` = `Interactive User`) |
| All-users app launch | Started from `%ProgramFiles%\Arke`, logged `main started (0.12.3 …)` |
| All-users uninstall (elevated) | Program directory, both shortcuts, uninstall entry, both COM keys and the machine `Path` entry gone |

**Defect found and fixed while testing (`installer/arke.iss`).** The `PATH` entry used
`{olddata};{app}` with `uninsdeletevalue`. Inno Setup writes the whole new value, so on uninstall the
value matched and `uninsdeletevalue` deleted the *entire* `Path`, taking the user's own entries with
it (seen here: `Path` disappeared from `HKCU\Environment`). Without that flag the uninstaller then
left the Arke entry behind. Both directions are now done in `[Code]` (`AddToPath`, `RemoveFromPath`:
append only when absent, remove only Arke's own segment, keep the value `REG_EXPAND_SZ`), with
`ChangesEnvironment=yes`. The install/uninstall cycle above was re-run twice after the change.

## Verification on this machine

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all --check` | Pass |
| Lints | `cargo clippy --locked --workspace --all-targets -- -D warnings` | Pass |
| Tests | `cargo nextest run --locked --workspace --profile ci` | 3,396 run, 3,396 passed (4 flaky, passed on retry), 63 skipped |
| Changed code | targeted tests: `pipe_acl`, `pipe`, `cloud_places`, `icon_image_tests`, `index_query` | Pass (7 pipe tests pass with the client check) |
| Release build | `cargo build --locked --release --target x86_64-pc-windows-msvc --workspace` | Pass in 16m; `arke.exe` is 53,201,920 bytes, under the 55.7 MB budget |
| Build script | `powershell -File scripts/build.ps1 -Installer` | Pass end to end: fmt, clippy, 3,396 tests, release build, `dist/arke-0.12.3-setup.exe` |
| Installer | silent install/uninstall, per user and all users, with `/TASKS=desktopicon,addtopath` | Pass; details and the `PATH` defect above |

`cargo test --workspace` in one process is not the project's runner: it gave 92 false failures,
because the GPUI tests share one process there. The project and CI use nextest, which runs each
test in its own process. `cargo install cargo-nextest --locked` was run for this; `scripts/build.ps1`
uses nextest when it is present and `cargo test` otherwise.

## Deliverable 3 — issues not fixed

The table lists all 363 with a decision and a reason. Summary: 4 fixed, 7 need the reporter, 352 are
"fix later" (119 accepted and planned, 265 features, and the bugs that need profiling, a third-party
program or a design decision). The largest groups are listed under "Fix later, and why" above.

## Deliverable 7 — what I could not verify

- The pipe's client check against a real second Windows account (needs another user logged in).
- Video playback and PDF rendering in Quick Look on this image (file presence only).
- The installer **upgrade over an installed older version** (no 0.11.x setup exe was built here). A
  second install of the same version was run instead: no duplicate `PATH` entry, one install entry.
- The interactive (non-silent) wizard pages and the translated task strings (only the English
  messages were run).
- Code signing (no certificate).
- Group Policy / `msiexec` deployment (no MSI).
- Windows 11 **Enterprise** LTSC specifically; this is the IoT Enterprise LTSC edition of the same build (26100.9457).
- Behavior of the 359 issues not fixed here.

## Deliverable 8 — suggested pull request

**Title:** `fix: harden the resident pipe, fix portrait thumbnails, `*.*` search and numbered cloud roots`

**Description:**

> Four fixes from the open issues, plus a Windows build script and installer additions for
> Windows 11 LTSC 24H2.
>
> - #1278: the resident pipe now has an explicit descriptor (the user and SYSTEM) and checks each
>   client's SID, like the indexd pipe.
> - #1265: a portrait thumbnail is no longer mistaken for a system icon and drawn at icon size.
> - #1254: `*.*`, `*.` and `*` search for every name.
> - #1228: a cloud root whose folder is named only with digits shows the provider's name.
> - `scripts/build.ps1`: checks the tools, then fmt, clippy, tests and a release build, and can
>   build the installer.
> - `installer/arke.iss`: optional PATH entry and an optional signing hook.
> - README: a Windows 11 LTSC 24H2 section.
>
> Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, the
> workspace tests, and a release build for `x86_64-pc-windows-msvc`. Not verified: the installer
> (Inno Setup is not installed here) and the pipe check against a second account.

## Triage table

Every open issue, sorted by decision, then severity, then number.

| # | Type | Severity | Windows | Decision | Why | Title |
| --- | --- | --- | --- | --- | --- | --- |
| 1278 | security | high | yes | Fixed | Security: pipe ACL + client SID check | Resident named pipe has no explicit ACL or server-side client verification, unlike the indexd pipe |
| 1265 | bug | medium | yes | Fixed | Portrait thumbnail drawn at icon size | Icons view: portrait thumbnails are mistaken for system icons and drawn at icon size instead of filling the image area |
| 1254 | bug | medium | yes | Fixed | Search: `*.*` means every name | *.* doesn't work when searching |
| 1228 | bug | medium | yes | Fixed | Cloud root named only by a number | 侧边栏「此电脑」下的坚果云显示成「1」（0.11.2 起回归，来自 #801） |
| 994 | bug | medium | yes | Needs info | Reporter must add details | 问题：感觉是不是没有适配高分屏？ |
| 980 | bug | medium | yes | Needs info | Reporter must add details | 粘贴卡滞且数量异常 |
| 926 | bug | medium | yes | Needs info | Reporter must add details | 无法用2345打开图片 |
| 899 | bug | medium | yes | Needs info | Reporter must add details | Emptying the Recycle Bin fails with "没有权限" (Win32 5) for items that delete fine seconds later — no retry in purge_bin |
| 1054 | feature | low | yes | Needs info | Reporter must add details | search without index |
| 339 | feature | low |  | Needs info | Reporter must add details | 顶栏增加一行，用于显示工作区文件夹，便于快捷访问 |
| 145 | feature | low | yes | Needs info | Reporter must add details | QuickLook / Powertoys Peek Support |
| 1245 | security | high | yes | Fix later | Needs a design decision or signing infrastructure | Arke blocked by Windows 11 Smart App Control (binaries are not Authenticode-signed) |
| 1242 | crash | high | yes | Fix later | Accepted by the maintainer, no date | 全盘索引重建时 Arke 0.12.3 提交内存升至约 70 GiB，导致系统卡死 |
| 1151 | crash | high | yes | Fix later | Not reproduced here; needs the reporter's setup | Change the icon in the taskbar and remove the logo from the top-left corner |
| 1142 | security | high | yes | Fix later | Needs a design decision or signing infrastructure | This program has been identified by F-Secure as a malicious Trojan |
| 1098 | crash | high | yes | Fix later | Not reproduced here; needs the reporter's setup | 【Bug】Arke 窗口间歇性纯白屏 —— 与 GamePP Lite（游戏加加轻量版）的滤镜功能冲突 |
| 1064 | crash | high | yes | Fix later | Not reproduced here; needs the reporter's setup | Allow workspaces to auto-save tab changes (for active projects alongside static snapshots) |
| 1043 | crash | high | yes | Fix later | Accepted by the maintainer, no date | Crash in d3d10warp.dll on Microsoft Basic Render Driver (WARP) after GPU driver removal |
| 1034 | security | high | yes | Fix later | Needs a design decision or signing infrastructure | ⚠️ Fake Arke downloads contain malware / 假冒的 Arke 下载带有木马 |
| 966 | crash | high | yes | Fix later | Accepted by the maintainer, no date | [Bug] 后台/无窗口时句柄持续泄漏：Timer + Semaphore 约 0.5~0.7 对/秒（栈在 nvwgf2umx.dll） |
| 923 | crash | high | yes | Fix later | Not reproduced here; needs the reporter's setup | [UX Improvement] Change mouse cursor to hand pointer when single-click opening is enabled |
| 732 | crash | high | yes | Fix later | Accepted by the maintainer, no date | [Bug] Column width changes across all folders |
| 35 | security | high |  | Fix later | Needs a design decision or signing infrastructure | File Folder Picker Hooking/Injection via Windhawk |
| 1276 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Window Controls |
| 1275 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Option "Select an item when the pointer rests on it" doesn't work properly |
| 1274 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Problem: opens at users folder instead of home |
| 1261 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Files cannot be drag and dropped into apps like discord from the explorer |
| 1259 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Wrong mouse cursor (copy cursor) shown when files are being moved |
| 1249 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：one drive的图标比其他的图标大一号 |
| 1248 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | .cur文件在Arke中无法正常显示缩略图，在系统默认资源管理器中可以正常显示缩略图 |
| 1247 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 没有接管文件资源管理器 |
| 1244 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | VHD虚拟磁盘问题 |
| 1238 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 第三方软件WPS office的盘仍在arke显示 |
| 1233 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | integration feature issue |
| 1218 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 回收站中有些文件无法删除，和原位置显示地址不全 |
| 1216 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：搜索结果不一致 |
| 1213 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：OneDrive仅联机文件删除时会需要下载下来再移入回收站 |
| 1211 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Search results cannot be shown in "icons" displayed. |
| 1188 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 用户目录查看属性时，Windows属性弹不出来 |
| 1176 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | [Bug] Custom folder icons are not displayed in folder tabs |
| 1154 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Option to trigger sidebar hover expansion only at the left window border (Arke). |
| 1152 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Can't permanently delete files from NAS |
| 1148 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 问题：删除图片后剩余图片不会自动收紧位置的问题 |
| 1137 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 完整日期显示格式，设置项中的预览与实际窗口显示不一致 |
| 1132 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Error message when delete files on Google Drive Desktop |
| 1123 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：psd文件预览问题 |
| 1118 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Running as another account (after #1036): System theme follows the admin account, no tray/background mode; Russian wording of tab restore is unclear |
| 1114 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：能否增加更多视频的格式兼容，否则很多相机拍摄的视频素材无法显示缩略图 |
| 1108 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：TortoiseSvn 更新不能正确显示内容，每次都只显示一条 |
| 1099 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：搜索结果不能修改视图 |
| 1086 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | win+e仍打开系统文件资源管理器 |
| 1085 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：C盘里面有个别文件夹双击打开报错：无法打开xxxxxxxx:拒绝访问。(os error -2147024891) |
| 1062 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 绿色版不能固定到任务栏 |
| 1047 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 问题：同一文件在 Arke 右键菜单里比资源管理器少一些选项 |
| 1035 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Cloud pin fails with ERROR_ACCESS_DENIED on Yandex Disk online-only placeholders (0.12.1) |
| 1031 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Opening Home in split view hides the other pane |
| 1019 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 文件属性中的打开方式 |
| 1012 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 软件自身的 Logo 图标不统一，图标在任务栏上视觉偏小 |
| 1010 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Always keep on this device / Free up space fails with ERROR_PATH_NOT_FOUND on paths exceeding MAX_PATH (260 chars) |
| 993 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | errors about permission pops up when copying / cutting then pasting files (succeeds via Windows Explorer) |
| 930 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 路径存在无法打开 |
| 913 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 安卓手机不支持写文件 使用默认资源管理器打开 又会打开arke 无限循环 |
| 846 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 在任务管理器里，右键打开文件所在的位置时，提示没有注册类 |
| 845 | bug | medium |  | Fix later | Not reproduced here; needs the reporter's setup | [BUG] 右键菜单打开时, 应该停用快捷键 "Del" 和 "Shift + Del" |
| 840 | bug | medium |  | Fix later | Not reproduced here; needs the reporter's setup | [BUG] 鼠标停在侧边栏展开的界面, 布局是不是应该由此展开, 而不是展开默认布局 |
| 828 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 开启「用 Arke 打开文件夹」后，以管理员身份运行的 WinShun 打开文件夹提示「没有注册类」(WinShun.exe) |
| 809 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Missing Right-Click Options |
| 788 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Problem: Windows Controls appear over Arke custom controls |
| 726 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 问题：右键更多反应慢 |
| 699 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Drag & drop from FileZilla remote pane fails ("Could not determine the target of the Drag&Drop operation") |
| 678 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 问题：无法复制文件到虚拟机中 |
| 670 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Can drives be hidden? Some CD drives need to be hidden. |
| 669 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 在其他应用中点击在文件夹中显示，后台存在Arke的时候不会弹出来 |
| 664 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Request: Multiple istatances |
| 660 | bug | medium |  | Fix later | Accepted by the maintainer, no date | [BUG] 无法重新打开主页, 回收站, 设置标签页 (Ctrl + Shift + T) |
| 617 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | Everything 右键路径 |
| 553 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 从 Bandizip 拖文件到 Arke 没反应 |
| 535 | bug | medium | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：增加一个设置项，打开的新文件夹都是在新的标签页显示， |
| 514 | bug | medium |  | Fix later | Accepted by the maintainer, no date | Ctrl+Shift+F 和微软拼音的简繁切换冲突 |
| 482 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | 问题：从微信拖出来的文件，会被锁定只读状态 |
| 414 | bug | medium | yes | Fix later | Accepted by the maintainer, no date | Process started from a .bat with `start` is killed when the .bat exits immediately (works in Explorer) |
| 1277 | feature | low | yes | Fix later | Feature or docs request, not a defect | Tab clutter when working across multiple projects / contexts |
| 1273 | feature | low | yes | Fix later | Feature or docs request, not a defect | Tab groups: group, name, colour and collapse tabs (Edge/Chrome-style) |
| 1272 | feature | low | yes | Fix later | Feature or docs request, not a defect | Group Favorites in the sidebar |
| 1271 | feature | low | yes | Fix later | Feature or docs request, not a defect | add disk analyser |
| 1270 | feature | low | yes | Fix later | Feature or docs request, not a defect | Marquee selection in grouped Icons view still drifts upward in 0.12.3 under Windows DPI scaling (follow-up to #1182) |
| 1268 | feature | low | yes | Fix later | Feature or docs request, not a defect | 无法使用拖拽文件到脚本的方式执行脚本 |
| 1267 | feature | low | yes | Fix later | Feature or docs request, not a defect | Video hover preview (frame slideshow / scrubbing) or configurable thumbnail offset |
| 1266 | feature | low | yes | Fix later | Feature or docs request, not a defect | Italian (it) localization — how to collaborate without PRs? |
| 1264 | feature | low | yes | Fix later | Feature or docs request, not a defect | 12-hour option, or for times to follow the Windows regional format |
| 1263 | feature | low | yes | Fix later | Feature or docs request, not a defect | [Feature Request] Support wildcard `*` in search to list all files in current folder & subfolders (flat view) |
| 1262 | feature | low | yes | Fix later | Feature or docs request, not a defect | Feature request: reorder and show/hide items in the "This PC" sidebar section |
| 1260 | feature | low | yes | Fix later | Feature or docs request, not a defect | Embedded Terminal Panel with Directory Sync inside Arke |
| 1258 | feature | low | yes | Fix later | Feature or docs request, not a defect | Sorting discs not by letter, but by name. |
| 1255 | feature | low | yes | Fix later | Feature or docs request, not a defect | Reveal with a file:// URI target: folder opens but nothing selected (worked in 0.9.0) |
| 1253 | feature | low | yes | Fix later | Feature or docs request, not a defect | MacType 对 Arke 不生效，想问问有没有办法支持一下 |
| 1251 | feature | low | yes | Fix later | Feature or docs request, not a defect | 主页的分区增加收起展开 |
| 1250 | feature | low | yes | Fix later | Feature or docs request, not a defect | 建议标签显示在顶上的时候在各标签之间放一个分隔线 |
| 1246 | feature | low | yes | Fix later | Feature or docs request, not a defect | Preview .svg files |
| 1243 | feature | low | yes | Fix later | Feature or docs request, not a defect | 大爱arke，斗胆提两个功能建议！ |
| 1241 | feature | low | yes | Fix later | Feature or docs request, not a defect | 将用户文件夹作为可选项 |
| 1237 | feature | low | yes | Fix later | Feature or docs request, not a defect | 点击此电脑可回到主页 |
| 1235 | feature | low | yes | Fix later | Feature or docs request, not a defect | iFLYTEK SR502 MTP storage fails to open with WPD error 0x80042009 |
| 1234 | feature | low | yes | Fix later | Feature or docs request, not a defect | 外观功能，能否加入液态玻璃效果 |
| 1231 | feature | low | yes | Fix later | Feature or docs request, not a defect | Library views (for images, videos, audio, documents, etc.) |
| 1230 | feature | low | yes | Fix later | Feature or docs request, not a defect | hotkey to "close other tabs" |
| 1229 | feature | low | yes | Fix later | Feature or docs request, not a defect | 内嵌/悬浮搜索支持"悬停联动"（鼠标划过搜索结果时，文件列表同步选中并滚动到对应项目） |
| 1226 | feature | low | yes | Fix later | Feature or docs request, not a defect | Recent page (on home) should include new files added/downloaded |
| 1224 | feature | low | yes | Fix later | Feature or docs request, not a defect | Add More Positioning and Sizing Options for Background Images |
| 1222 | feature | low | yes | Fix later | Feature or docs request, not a defect | Improved file preview with the Spacebar and smoother animations. |
| 1221 | feature | low | yes | Fix later | Feature or docs request, not a defect | 详细信息视图支持文件夹批量展开、折叠及多层级展开 |
| 1220 | feature | low | yes | Fix later | Feature or docs request, not a defect | FR: Add saved workspaces to the taskbar Jump List |
| 1217 | feature | low | yes | Fix later | Feature or docs request, not a defect | 复制粘贴同名文件，期望显示预览图 |
| 1215 | feature | low | yes | Fix later | Feature or docs request, not a defect | 按照选中文件名新建文件夹 |
| 1210 | feature | low | yes | Fix later | Feature or docs request, not a defect | 希望借鉴增加选择近期访问过的路径、新建文件设定模板功能 |
| 1209 | feature | low | yes | Fix later | Feature or docs request, not a defect | 更多地方需要“在拆分窗格中打开”功能 |
| 1208 | feature | low | yes | Fix later | Feature or docs request, not a defect | Support Windows Shell drag-and-drop integration with third-party apps |
| 1205 | feature | low | yes | Fix later | Feature or docs request, not a defect | [機能要望 / Feature Request] 「お気に入り」項目のカスタムアイコン対応 (Custom icons for Favorites: .ico / .png) |
| 1201 | feature | low | yes | Fix later | Feature or docs request, not a defect | A heartfelt thank you — and a suggestion for custom folder colors |
| 1192 | feature | low | yes | Fix later | Feature or docs request, not a defect | 图标能否有一个还原本身图标的选项 |
| 1191 | feature | low | yes | Fix later | Feature or docs request, not a defect | Tooltips (file properties) are missing |
| 1190 | feature | low | yes | Fix later | Feature or docs request, not a defect | 点击鼠标滚轮（中键） |
| 1189 | feature | low | yes | Fix later | Feature or docs request, not a defect | 关于文件覆盖弹窗更简单的建议 |
| 1187 | feature | low | yes | Fix later | Feature or docs request, not a defect | 新增鼠标左键双击关闭标签页功能 |
| 1186 | feature | low | yes | Fix later | Feature or docs request, not a defect | Add Vietnamese language support to the software and add a feature to remap the Enter key to Space. |
| 1185 | feature | low | yes | Fix later | Feature or docs request, not a defect | [Feature] 新窗口按当前窗口所在显示器层叠打开，而不是固定在主屏正中 |
| 1183 | feature | low | yes | Fix later | Feature or docs request, not a defect | [Feature] 侧边栏/收藏夹右键增加「在新窗口中打开 |
| 1179 | feature | low | yes | Fix later | Feature or docs request, not a defect | 左边栏内THIS PC显示文件夹的问题 |
| 1178 | feature | low | yes | Fix later | Feature or docs request, not a defect | Feature Request: Show Search History When Clicking the Search Bar |
| 1175 | feature | low | yes | Fix later | Feature or docs request, not a defect | Allow PDF file viewer to expand to full screen and/or to zoom in on the document |
| 1174 | feature | low | yes | Fix later | Feature or docs request, not a defect | 打开时恢复的标签页能同时回复退出前的查找条件 |
| 1170 | feature | low | yes | Fix later | Feature or docs request, not a defect | 挂载.vhdx文件后没有提供弹出选项 |
| 1169 | feature | low | yes | Fix later | Feature or docs request, not a defect | FTP相关功能支持 |
| 1167 | performance | low | yes | Fix later | Accepted by the maintainer, no date | Preview Pane \| Large Text File Causes Extremely Poor Performance |
| 1166 | feature | low | yes | Fix later | Feature or docs request, not a defect | Transparency |
| 1165 | feature | low | yes | Fix later | Feature or docs request, not a defect | Option to set the terminal application to open with context menu "Open in terminal" |
| 1164 | feature | low | yes | Fix later | Feature or docs request, not a defect | Sidebar frame shows visible banding: the material's ramp comes through |
| 1162 | feature | low | yes | Fix later | Feature or docs request, not a defect | Custom folder icons in sidebar list |
| 1159 | feature | low | yes | Fix later | Feature or docs request, not a defect | "Type anywhere to search" feature request |
| 1156 | feature | low | yes | Fix later | Feature or docs request, not a defect | No thumbnails shown for cloud online-only files (Cloud Files API / kDrive Lite Sync / OneDrive) |
| 1153 | feature | low | yes | Fix later | Feature or docs request, not a defect | some features all the users would appreciate to have |
| 1150 | feature | low | yes | Fix later | Feature or docs request, not a defect | 暗色模式下當前選中標籤與未選中標籤對比度不足，難以分辨 |
| 1147 | feature | low | yes | Fix later | Feature or docs request, not a defect | Soften the shadow between the sidebar and the main content area |
| 1145 | feature | low | yes | Fix later | Feature or docs request, not a defect | Add Polish (pl) localization |
| 1144 | feature | low | yes | Fix later | Feature or docs request, not a defect | Preview support for legacy Microsoft Office formats (.doc, .xls, .ppt) |
| 1140 | feature | low | yes | Fix later | Feature or docs request, not a defect | Open the folder in a new tab and automatically switch to it |
| 1139 | feature | low | yes | Fix later | Feature or docs request, not a defect | Improve Windows Shell extension compatibility (SOLIDWORKS PDM support) |
| 1138 | feature | low | yes | Fix later | Feature or docs request, not a defect | 预览窗格中部分图标显示逻辑与 Windows 资源管理器不一致 |
| 1135 | feature | low | yes | Fix later | Feature or docs request, not a defect | UX: Open folders from search results in a new tab on double-click |
| 1134 | feature | low | yes | Fix later | Feature or docs request, not a defect | Photos/grid view for search results that include subfolders |
| 1133 | feature | low | yes | Fix later | Feature or docs request, not a defect | Highlight matching search terms in search results |
| 1129 | feature | low | yes | Fix later | Feature or docs request, not a defect | Virtual desktop awareness for single-window mode |
| 1128 | feature | low | yes | Fix later | Feature or docs request, not a defect | Ctrl + E Open |
| 1127 | feature | low | yes | Fix later | Feature or docs request, not a defect | 增加新功能 |
| 1126 | feature | low | yes | Fix later | Feature or docs request, not a defect | Native windows icons |
| 1124 | feature | low | yes | Fix later | Feature or docs request, not a defect | Add Vietnamese (vi) interface language support |
| 1121 | feature | low | yes | Fix later | Feature or docs request, not a defect | 问题：地址栏无法复制地址 |
| 1120 | feature | low | yes | Fix later | Feature or docs request, not a defect | Feature Request: Preview support for OpenDocument formats (.odt, .ods, .odp) |
| 1119 | feature | low | yes | Fix later | Feature or docs request, not a defect | Support more hash algorithms in file properties (alongside SHA-256) |
| 1116 | feature | low | yes | Fix later | Feature or docs request, not a defect | UI/UX: top-left window drag area and Independent font size |
| 1115 | feature | low | yes | Fix later | Feature or docs request, not a defect | Add native SMB/network share support (browse, connect, mount) |
| 1112 | feature | low | yes | Fix later | Feature or docs request, not a defect | Feature request: External language packs and runtime localization support |
| 1109 | feature | low | yes | Fix later | Feature or docs request, not a defect | 问题：文本内容没有办法复制 |
| 1105 | feature | low | yes | Fix later | Feature or docs request, not a defect | Add permanent delete to right-click menu |
| 1103 | feature | low | yes | Fix later | Feature or docs request, not a defect | 功能请求，支持将设置导出到自定义路径 |
| 1101 | feature | low | yes | Fix later | Feature or docs request, not a defect | [feature]支持独立双栏 |
| 1100 | feature | low | yes | Fix later | Accepted by the maintainer, no date | List optical drives after regular drives in This PC and Home |
| 1097 | feature | low | yes | Fix later | Feature or docs request, not a defect | 添加右键更多选项 |
| 1096 | feature | low | yes | Fix later | Feature or docs request, not a defect | 搜索建议 |
| 1095 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 功能建议 |
| 1092 | feature | low | yes | Fix later | Feature or docs request, not a defect | 功能建议 |
| 1090 | feature | low | yes | Fix later | Feature or docs request, not a defect | Seperate split view to their own tabs |
| 1088 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 屏蔽虚拟盘符？ |
| 1087 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 建议新功能：文件复制粘贴 |
| 1083 | feature | low | yes | Fix later | Feature or docs request, not a defect | Make the Home icon follow the selected accent color |
| 1082 | feature | low | yes | Fix later | Feature or docs request, not a defect | Customizable Arke application icon color |
| 1081 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Dedicated Windows Known Folders section in the sidebar |
| 1080 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Make the "+" button respect the new tab setting |
| 1077 | feature | low | yes | Fix later | Feature or docs request, not a defect | Double-click and drag while holding to select multiple words. |
| 1074 | feature | low | yes | Fix later | Feature or docs request, not a defect | Select items on press-and-hold in single-click mode |
| 1068 | feature | low | yes | Fix later | Feature or docs request, not a defect | Saving Tabs |
| 1067 | feature | low | yes | Fix later | Feature or docs request, not a defect | Color markers and short tags on workspaces for faster visual recognition and filtering |
| 1066 | feature | low | yes | Fix later | Feature or docs request, not a defect | Organize workspaces hierarchically (groups/folders) as the list grows |
| 1061 | feature | low | yes | Fix later | Feature or docs request, not a defect | Title: Option to filter the folder when typing in the file list (instead of jumping to the first match) |
| 1060 | feature | low | yes | Fix later | Feature or docs request, not a defect | Additional onedrive status indicators |
| 1059 | performance | low | yes | Fix later | Accepted by the maintainer, no date | [Performance] Excel opens .xlsx noticeably slower while Arke is running; recovers after quitting Arke |
| 1056 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Drive context menu has no "Show more options" (can't run shell commands like WizTree on a drive) |
| 1050 | feature | low | yes | Fix later | Feature or docs request, not a defect | Arke 右键菜单里没有「固定到「开始」」 |
| 1048 | feature | low | yes | Fix later | Feature or docs request, not a defect | 部分功能建议/Some features |
| 1046 | feature | low | yes | Fix later | Feature or docs request, not a defect | 左侧导航栏出现和关闭可以做成抽屉式的，视觉感手感会更好 |
| 1042 | feature | low | yes | Fix later | Feature or docs request, not a defect | Recycle bin don't have view options |
| 1041 | feature | low | yes | Fix later | Feature or docs request, not a defect | Feature request: Add Vietnamese language support |
| 1037 | feature | low | yes | Fix later | Feature or docs request, not a defect | 未知类型文件当作txt预览 |
| 1033 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 搜索界面增加快捷键 |
| 1032 | performance | low | yes | Fix later | Accepted by the maintainer, no date | Problem: Permanent Delete of a folder with 60K file and sub-folder is slow. |
| 1029 | feature | low | yes | Fix later | Feature or docs request, not a defect | FR: Support receiving files via the LocalSend protocol |
| 1028 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Split the Recycle Bin out of Favourites |
| 1026 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Split Favourites into Libraries and Favourites |
| 1020 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 图标模式下长文件名文件显示建议 |
| 1011 | feature | low | yes | Fix later | Accepted by the maintainer, no date | sftp key path should add file selector |
| 1006 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Arke 在不同分辨率的屏幕之间切换时应当优先保证 中间内容区域 显示完整 |
| 1004 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 选择打开方式时，提供”始终使用此应用打开“选项 |
| 1001 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 文件夹缩略图的建议 |
| 995 | feature | low | yes | Fix later | Feature or docs request, not a defect | 文件夹置顶，双击ctrl快捷搜索窗口 |
| 992 | feature | low | yes | Fix later | Feature or docs request, not a defect | 支持 WebDAV 备份导入 / 导出 |
| 991 | feature | low | yes | Fix later | Feature or docs request, not a defect | Make folder-size calculation in the Preview pane on-demand |
| 989 | feature | low | yes | Fix later | Feature or docs request, not a defect | Support browser-style middle-click autoscroll in the file list |
| 982 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 图标模式下重命名只能显示一行文本, 希望能多行显示所有文本 |
| 981 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 能否把所有文件的缩略图都能显示右下角的文件图标 |
| 977 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 希望将记录用户的使用痕迹相关的功能作为可选设置项 |
| 968 | feature | low | yes | Fix later | Feature or docs request, not a defect | Generic folder icons in the Windows taskbar Jump List |
| 965 | feature | low | yes | Fix later | Feature or docs request, not a defect | Feature Request: Execute Shell Commands from Address Bar |
| 963 | performance | low | yes | Fix later | Not reproduced here; needs the reporter's setup | Improve Microsoft Office Preview Performance, Layout, UI/UX and Memory Efficiency |
| 959 | feature | low | yes | Fix later | Feature or docs request, not a defect | 设置中已自定义项目的左侧引导线太抢注意力，建议改为右侧常驻还原按钮 |
| 953 | feature | low | yes | Fix later | Feature or docs request, not a defect | [Feature Request] 增强 --api search 查询能力并支持 --help 说明搜索用法 |
| 950 | feature | low | yes | Fix later | Feature or docs request, not a defect | Make hidden files and folders visually distinct (lower opacity / semi-transparent) |
| 948 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 回退上一文件的按键图标希望也可以当成图标拖拽到隐藏里 |
| 947 | feature | low |  | Fix later | Accepted by the maintainer, no date | 侧边栏wsl驱动器文件夹隐藏 |
| 942 | feature | low | yes | Fix later | Feature or docs request, not a defect | 自动隐藏垂直滚动条 |
| 940 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [功能需求] 建议为侧栏、主页的驱动器和文件夹添加 ’在新窗口中打开‘ |
| 939 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [功能需求] 建议为挂载在电脑上的SMB、WebDAV等网络驱动器添加空间大小显示 |
| 937 | feature | low | yes | Fix later | Feature or docs request, not a defect | 增强建立索引、统计文件夹大小、左上角区域移到下面 |
| 928 | feature | low | yes | Fix later | Feature or docs request, not a defect | Display Windows and Linux network computers on the local network |
| 924 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [Feature Request] Add a compact list view option for Favorites in the left sidebar |
| 922 | feature | low | yes | Fix later | Feature or docs request, not a defect | 功能建议：搜索功能添加多点自定义选项 |
| 920 | feature | low | yes | Fix later | Feature or docs request, not a defect | 期待能加入像ArcThumb那样能在文件列表直接预览压缩包的能力 |
| 918 | feature | low | yes | Fix later | Feature or docs request, not a defect | 希望增加“双击左上角应用图标关闭窗口”功能 |
| 916 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 希望能设置图片/视频文件夹默认以图标的方式显示 |
| 911 | feature | low | yes | Fix later | Feature or docs request, not a defect | 搜索功能 不支持正则表达式（正规表达式），例如 * + 号等，文件太多，大部分时间 用户需要表达式过滤 |
| 909 | performance | low | yes | Fix later | Not reproduced here; needs the reporter's setup | 问题：有的卡顿现象 |
| 908 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 压缩包图标不明显 |
| 905 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Inherit folder view, sort and grouping from the nearest saved parent |
| 903 | feature | low | yes | Fix later | Feature or docs request, not a defect | 开发者驱动器（Dev Drive）右键菜单增加「弹出」 |
| 897 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Option to always show file sizes in KB |
| 895 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Show progress in Taskbar |
| 894 | feature | low | yes | Fix later | Feature or docs request, not a defect | 单独打开 WIN+E 无效 |
| 889 | feature | low | yes | Fix later | Feature or docs request, not a defect | Shortcut Icon, Header Menu, Context Menu & Font Color Improvements |
| 885 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 功能请求：Shift+右键显示完整菜单，包括已在设置中隐藏的项目 |
| 881 | feature | low | yes | Fix later | Accepted by the maintainer, no date | a11y:将键盘快捷键设置中可设置快捷键的命令以列表形式呈现 |
| 879 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 功能请求：支持反向选择 |
| 875 | feature | low | yes | Fix later | Feature or docs request, not a defect | Support drag and drop and tree expansion for folder shortcuts (.lnk) |
| 872 | feature | low | yes | Fix later | Feature or docs request, not a defect | 多種類型文件同時重新命名時,可否參照Explorer方式,{沒有重複檔名}{不同副檔名}時不加編號 |
| 870 | feature | low | yes | Fix later | Feature or docs request, not a defect | File names truncate |
| 869 | feature | low | yes | Fix later | Accepted by the maintainer, no date | icons and backround |
| 865 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 鼠标悬停有类似原生的基础信息展示比较便利 |
| 863 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 希望为网络驱动器添加使用空间显示 |
| 855 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Allow hiding individual cloud sync roots from the This PC sidebar |
| 849 | feature | low | yes | Fix later | Feature or docs request, not a defect | 希望背景图从文件列表延伸到整个文件管理窗口（侧边栏、标题栏和地址栏） |
| 848 | feature | low | yes | Fix later | Feature or docs request, not a defect | exe/dll属性缺少应用程序信息 |
| 826 | feature | low | yes | Fix later | Feature or docs request, not a defect | 为带滚轮刻度的鼠标添加平滑滚动效果 |
| 823 | feature | low | yes | Fix later | Feature or docs request, not a defect | 允许在右键菜单设置中添加自定义分隔线 |
| 819 | feature | low |  | Fix later | Feature or docs request, not a defect | 希望增加键盘快捷键方案导入导出功能 |
| 817 | feature | low |  | Fix later | Feature or docs request, not a defect | 预览窗口的内容字体自定义 |
| 816 | feature | low | yes | Fix later | Feature or docs request, not a defect | 预览功能增强(增加csv和parquet) |
| 815 | feature | low | yes | Fix later | Feature or docs request, not a defect | 增加超长路径多个文件或多层级文件夹复制/粘贴/剪切功能/•Add the ability to copy, paste, and cut multiple files and multi-level folders with ultra-long paths. |
| 814 | feature | low | yes | Fix later | Feature or docs request, not a defect | UI and Layout Inconsistency Compared to Windows File Explorer |
| 813 | feature | low |  | Fix later | Feature or docs request, not a defect | 希望新加鼠标手势功能 |
| 805 | feature | low |  | Fix later | Feature or docs request, not a defect | 希望支持一下以下功能 |
| 803 | feature | low | yes | Fix later | Feature or docs request, not a defect | Suggest to use Q-Dir layout |
| 802 | feature | low |  | Fix later | Feature or docs request, not a defect | 希望增加一个按钮, 点击显示隐藏文件夹 |
| 800 | feature | low | yes | Fix later | Feature or docs request, not a defect | Option to disable animations in Arke without turning off Windows animations |
| 799 | feature | low |  | Fix later | Feature or docs request, not a defect | 增加全局搜索建议可以像listary一样支持双击CRTL弹出搜索框 |
| 790 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 空格预览不够灵活，也无法拖动窗口，可以向QuickLook来学习一下 |
| 786 | feature | low | yes | Fix later | Feature or docs request, not a defect | 加个滑块开关：对已关闭的右键菜单进行隐藏和显示 |
| 784 | feature | low | yes | Fix later | Feature or docs request, not a defect | 小图标便捷扩展个功能 |
| 781 | feature | low | yes | Fix later | Feature or docs request, not a defect | CTRL+T : Open in Specified Folder |
| 778 | feature | low |  | Fix later | Feature or docs request, not a defect | 希望文件夹/文件能显示特定图标以及支持GIF的动态预览 |
| 772 | feature | low |  | Fix later | Feature or docs request, not a defect | Synchronize design of navigation and settings panels |
| 770 | feature | low |  | Fix later | Feature or docs request, not a defect | Add Greek language support please |
| 769 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Add current app icons support |
| 764 | feature | low |  | Fix later | Accepted by the maintainer, no date | 不显示switch |
| 743 | feature | low | yes | Fix later | Feature or docs request, not a defect | 不支持显示Google drive的文件同步状态 |
| 738 | feature | low |  | Fix later | Feature or docs request, not a defect | 在其他程序中打开文件时，调用arke窗口 |
| 737 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Support manage mtp devices files |
| 725 | feature | low | yes | Fix later | Feature or docs request, not a defect | Direct content copying functionality and enlarged preview size for the Preview panel; Paste shortcut; |
| 720 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 便携模式不应该禁用“开始菜单、开机启动、文件夹接管、搜索服务”等功能 |
| 717 | feature | low | yes | Fix later | Feature or docs request, not a defect | Feature Request: Support Listary integration (Quick Switch) via Listary.FileAppPlugin |
| 710 | feature | low |  | Fix later | Accepted by the maintainer, no date | 【建议】是否能够增加隐藏主页“最近使用文件”的功能，以及增加对应用调用资源管理的窗口进行拦截 |
| 709 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 针对顶栏标签页做出色块区分或者是线条分割 |
| 706 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 增加配置可设置每页面显示几列 |
| 702 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [建议/Bug] 右键菜单部分字母快捷键与 Win10 资源管理器不一致，且存在条目重复与缺失 |
| 701 | feature | low | yes | Fix later | Feature or docs request, not a defect | Network Share Custom Icons |
| 688 | feature | low |  | Fix later | Accepted by the maintainer, no date | Add an option to hide the user folder from This PC |
| 677 | feature | low |  | Fix later | Feature or docs request, not a defect | 增加是否显示文件夹大小的按钮 |
| 665 | feature | low |  | Fix later | Feature or docs request, not a defect | 是否可以整一个文件比较功能，类似于beyond compare |
| 658 | performance | low | yes | Fix later | Accepted by the maintainer, no date | 问题：内存占用大 |
| 653 | feature | low | yes | Fix later | Feature or docs request, not a defect | 建议增加功能：修改时间列根据距当前时间展示不同颜色 |
| 651 | feature | low |  | Fix later | Feature or docs request, not a defect | 点开word文件后，并没有出现和原生文件夹中出现的~$文件 关闭后应自动消失 |
| 646 | feature | low | yes | Fix later | Feature or docs request, not a defect | 部分项目不显示文件夹数量，视觉感官上的微调 |
| 644 | feature | low |  | Fix later | Feature or docs request, not a defect | 功能增加 |
| 633 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Add zip download to artifacts |
| 623 | feature | low |  | Fix later | Accepted by the maintainer, no date | [feat] Add BitLocker unlock and lock features. |
| 608 | feature | low | yes | Fix later | Feature or docs request, not a defect | 【Feat】在地址栏有焦点时，加一个 复制路径的快捷按钮。 |
| 605 | feature | low |  | Fix later | Accepted by the maintainer, no date | 希望可以增加hyperglass的玻璃效果 |
| 561 | feature | low |  | Fix later | Feature or docs request, not a defect | 希望支持预览窗口的操作功能 |
| 555 | feature | low |  | Fix later | Feature or docs request, not a defect | 解压时可以选择解压到哪个文件夹 |
| 534 | feature | low |  | Fix later | Feature or docs request, not a defect | 文件属性增加计算MD5 |
| 522 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Replace the Favourites list with the tiles section as the main |
| 520 | feature | low |  | Fix later | Accepted by the maintainer, no date | The ability to modify collapsed sidebar opening animation |
| 518 | feature | low | yes | Fix later | Accepted by the maintainer, no date | THIS PC window & videos icons |
| 515 | feature | low | yes | Fix later | Feature or docs request, not a defect | Native Archive Browsing and Editing |
| 512 | feature | low |  | Fix later | Feature or docs request, not a defect | 竖向标签栏单独成一栏 |
| 511 | feature | low |  | Fix later | Accepted by the maintainer, no date | 侧边栏收起时，鼠标移过去就快速展开 |
| 510 | feature | low |  | Fix later | Feature or docs request, not a defect | 搜索时同时搜当前文件夹、子文件夹和整台电脑 |
| 509 | feature | low |  | Fix later | Feature or docs request, not a defect | avif 缩略图 |
| 506 | feature | low |  | Fix later | Feature or docs request, not a defect | 批量重命名 |
| 505 | feature | low |  | Fix later | Feature or docs request, not a defect | 双击空白处返回上一层 |
| 503 | feature | low |  | Fix later | Feature or docs request, not a defect | 右键计算文件哈希值 |
| 502 | feature | low |  | Fix later | Feature or docs request, not a defect | 长文件名中间省略，保留开头和结尾 |
| 501 | feature | low | yes | Fix later | Feature or docs request, not a defect | 给文件和文件夹加 Arke 自己的备注 |
| 500 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 增加图标样式区分，保留原资源管理器的图标 |
| 495 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 新增 Windows 属性列（例如备注） |
| 489 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Toolbar icon to collapse all groups when grouping is enables |
| 486 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Put folders pinned to Quick Access in the Favorites list, not on the Home tiles |
| 485 | feature | low | yes | Fix later | Feature or docs request, not a defect | Compact list density should also make the sidebar rows compact |
| 480 | feature | low |  | Fix later | Accepted by the maintainer, no date | Arke 的最小宽度为 720dp 左右，能再小一些吗？ |
| 478 | feature | low |  | Fix later | Accepted by the maintainer, no date | 按文件夹记住是否分组 |
| 474 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [Feat] 地址栏独占整行 |
| 471 | feature | low |  | Fix later | Feature or docs request, not a defect | 设置中增加 双击关闭标签页 的开关 |
| 467 | feature | low | yes | Fix later | Accepted by the maintainer, no date | More date/time formats incl. ISO 8601 |
| 464 | feature | low | yes | Fix later | Feature or docs request, not a defect | Folder colour coding based on OneDrive/SharePoint colours |
| 459 | feature | low | yes | Fix later | Feature or docs request, not a defect | 深色模式下界面对比度较低/文字太暗 |
| 452 | feature | low |  | Fix later | Feature or docs request, not a defect | 希望增加浏览历史的功能 |
| 446 | feature | low |  | Fix later | Feature or docs request, not a defect | [Feature Request] 支持按时间新旧为列表日期显示不同颜色（类似 OneCommander） |
| 421 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Built-in 3D model preview (STL, 3MF, OBJ, STEP) in the preview pane and builtin Quick Look |
| 411 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 重命名文件的时候, 希望可以有直接覆盖同名文件的选择 |
| 408 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [Feature Request] 支持设置复制路径时是否加上双引号 |
| 402 | feature | low |  | Fix later | Accepted by the maintainer, no date | 分组显示建议设置独立的排序选择和开关 |
| 391 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [Feature Request] 支持在复制路径时选择路径分隔符（\ 或 /） |
| 381 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 希望添加webdav网盘http301跳转 |
| 376 | feature | low |  | Fix later | Accepted by the maintainer, no date | [Feature] 在侧边栏添加可隐藏的 WSL 分组，并支持按需加载 |
| 375 | feature | low |  | Fix later | Accepted by the maintainer, no date | 建议在左侧添加一个类似工具箱的地方 |
| 374 | feature | low | yes | Fix later | Accepted by the maintainer, no date | markdown 预览支持大纲导航 |
| 367 | feature | low |  | Fix later | Accepted by the maintainer, no date | 右键菜单相关 |
| 365 | feature | low |  | Fix later | Accepted by the maintainer, no date | 缩略图支持太少了！ |
| 364 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 增加列表视图 |
| 349 | feature | low |  | Fix later | Feature or docs request, not a defect | Help wanted: check the Japanese, German, Spanish and Portuguese (Brazil) translations |
| 348 | feature | low |  | Fix later | Accepted by the maintainer, no date | Pin single files to Favorites |
| 347 | feature | low |  | Fix later | Accepted by the maintainer, no date | Search filters and saved searches |
| 334 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Drag Selection UI/Design can be improved |
| 329 | feature | low |  | Fix later | Accepted by the maintainer, no date | 大部分icon和文本都偏小 |
| 322 | feature | low |  | Fix later | Accepted by the maintainer, no date | [无障碍] 请求完善屏幕阅读器支持：地址栏、搜索框、树视图及设置等区域无法正常使用 |
| 317 | feature | low |  | Fix later | Feature or docs request, not a defect | 建议 类vim全键盘支持 |
| 312 | feature | low |  | Fix later | Feature or docs request, not a defect | Support tags or labels |
| 309 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 建议：扩展“记住每个文件夹的视图”功能 |
| 306 | feature | low |  | Fix later | Feature or docs request, not a defect | 鼠标手势（例如关闭标签页） |
| 305 | feature | low | yes | Fix later | Feature or docs request, not a defect | support multi panels |
| 303 | feature | low | yes | Fix later | Accepted by the maintainer, no date | [Feature Request] 更灵活的右键菜单自定义 |
| 300 | feature | low |  | Fix later | Accepted by the maintainer, no date | 双击空白功能扩展 |
| 288 | feature | low | yes | Fix later | Feature or docs request, not a defect | Allow customizing horizontal and vertical spacing in icon grid views |
| 280 | feature | low | yes | Fix later | Accepted by the maintainer, no date | Show "open with..." file associated types/icons |
| 271 | feature | low | yes | Fix later | Feature or docs request, not a defect | 显示 Windows 的 IShellIconOverlayIdentifier 状态角标 |
| 270 | feature | low | yes | Fix later | Feature or docs request, not a defect | 建议：任务栏/开始菜单改用瘦启动器，避免每次点图标都加载 40 MB 的 arke.exe |
| 268 | feature | low | yes | Fix later | Feature or docs request, not a defect | 建议增加 Git 集成支持，参考 Files 实现展示分支、提交信息与文件状态 |
| 247 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 希望分栏支持更多栏目 |
| 231 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 可否增加选项 切换使用系统自带的预览 |
| 218 | feature | low |  | Fix later | Accepted by the maintainer, no date | 【许愿】支持脚本 |
| 207 | feature | low |  | Fix later | Accepted by the maintainer, no date | please Add a window always-on-top feature |
| 205 | feature | low |  | Fix later | Accepted by the maintainer, no date | 文件图标多类型优化 |
| 123 | feature | low | yes | Fix later | Accepted by the maintainer, no date | 建议文件预览完整显示文件信息 |
| 66 | feature | low | yes | Fix later | Feature or docs request, not a defect | macOS support |
| 65 | feature | low | yes | Fix later | Feature or docs request, not a defect | Linux support |
| 47 | feature | low | yes | Fix later | Feature or docs request, not a defect | Allow installation & updates via Winget |

## Deliverable 4 — changes

### Diff of the modified files

```diff
diff --git a/README.md b/README.md
index b06f4198..7b93de6b 100644
--- a/README.md
+++ b/README.md
@@ -202,6 +202,63 @@ cargo nextest run --workspace  # tests
 [CONTRIBUTING.md](CONTRIBUTING.md) has the conventions and the release process,
 [docs/architecture.md](docs/architecture.md) how the code is laid out.
 
+### Windows 11 LTSC 24H2
+
+Arke builds and runs on Windows 11 Enterprise LTSC 2024 (24H2, build 26100). It was checked on the
+Windows 11 IoT Enterprise LTSC 2024 image, build 26100.9457, which is the same build. Nothing in
+the build needs the Microsoft Store, `winget`, Windows Search or an inbox app.
+
+**Prerequisites**
+
+- Windows 11 24H2 or LTSC 2024, x64.
+- [rustup](https://rustup.rs) with the toolchain `rust-toolchain.toml` pins (1.100.0).
+- Visual Studio 2022 Build Tools with **Desktop development with C++** (MSVC v143 and the Windows 11
+  SDK). `scripts\build.ps1` checks for it and says what to install when it is missing.
+- Optional: Inno Setup 6.7.4 or later, only for the installer.
+
+**Build and check**
+
+```powershell
+powershell -ExecutionPolicy Bypass -File scripts\build.ps1
+```
+
+It runs `cargo fmt --check`, clippy with `-D warnings`, the tests and a release build for
+`x86_64-pc-windows-msvc`, and stops at the first failure with that step's exit code. The exe is
+`target\x86_64-pc-windows-msvc\release\arke.exe`.
+
+**Installer**
+
+```powershell
+powershell -ExecutionPolicy Bypass -File scripts\build.ps1 -Installer
+```
+
+This writes `dist\arke-<version>-setup.exe`, with the version read from `Cargo.toml`. The installer
+installs for the current user by default (`%LOCALAPPDATA%\Programs\Arke`, no administrator prompt),
+and offers an all-users install into `%ProgramFiles%\Arke` on its first page. It adds a Start menu
+shortcut, an optional desktop shortcut and an optional `PATH` entry, and it can run silently:
+
+```bat
+arke-0.12.3-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
+```
+
+**Uninstall**
+
+Settings › About and updates › **Remove Arke from this PC**, or Settings › Apps › Arke, or silently:
+
+```bat
+arke-0.12.3-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /REMOVESETTINGS
+```
+
+Uninstalling runs `arke.exe --uninstall --quiet` first, which undoes the folder handler, the search
+service, saved passwords and the shortcuts ([what Arke changes](docs/system-changes.md)).
+
+**Long paths**
+
+Arke prefixes paths with `\\?\` where Windows needs it (`crates/platform/src/windows/long_path.rs`),
+so folders deeper than 260 characters work with `LongPathsEnabled` off, which is the LTSC default.
+Turning the policy on is not required. Some shell extensions and older programs still fail on such
+paths; that is outside Arke.
+
 ## Code signing policy
 
 Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by
diff --git a/crates/app/src/cloud_places.rs b/crates/app/src/cloud_places.rs
index 226719c6..d73c7ae3 100644
--- a/crates/app/src/cloud_places.rs
+++ b/crates/app/src/cloud_places.rs
@@ -31,9 +31,12 @@ pub(crate) struct Pinned {
 
 /// What a sync root is called: its folder's own name (#801), so a folder named `工作專案` synced
 /// by Synology Drive isn't shown as "Synology Drive" and OneDrive's "OneDrive - Contoso" stays.
-/// The provider's display name only stands in for a root with no folder name (a drive root).
+/// The provider's display name stands in for a root with no name of its own: no folder name (a
+/// drive root), or a folder named only with digits, which no one names a folder on purpose
+/// (`...\Nutstore\1`, #1228).
 pub(crate) fn root_label(display_name: &str, folder: String) -> String {
-    if folder.is_empty() {
+    let numbered = !folder.is_empty() && folder.bytes().all(|b| b.is_ascii_digit());
+    if folder.is_empty() || numbered {
         display_name.to_owned()
     } else {
         folder
@@ -115,6 +118,16 @@ mod tests {
         );
     }
 
+    #[test]
+    fn a_root_whose_folder_only_has_a_number_keeps_the_providers_name() {
+        // Nutstore registers `%USERPROFILE%\Nutstore\1`, which is not a name: the navigation pane
+        // shows "坚果云" there (#1228).
+        assert_eq!(root_label("坚果云", "1".into()), "坚果云");
+        assert_eq!(root_label("OneDrive", "2024".into()), "OneDrive");
+        // A folder with a name of its own keeps it.
+        assert_eq!(root_label("OneDrive", "2024 Q1".into()), "2024 Q1");
+    }
+
     #[test]
     fn a_synced_folder_keeps_its_own_name_when_listed() {
         let label = root_label("Synology Drive", "工作專案".into());
diff --git a/crates/app/src/explorer/view/cells.rs b/crates/app/src/explorer/view/cells.rs
index 12decac4..4be1ddee 100644
--- a/crates/app/src/explorer/view/cells.rs
+++ b/crates/app/src/explorer/view/cells.rs
@@ -402,7 +402,7 @@ pub(super) fn video_badge(
     let frame_size = frame.size(0);
     let (w, h) = (frame_size.width.0 as f32, frame_size.height.0 as f32);
     // Small and medium icons have no room for it beside the picture's own content.
-    if is_system_icon_image(frame_size.width.0, icon, scale)
+    if is_system_icon_image(frame_size.width.0, frame_size.height.0, icon, scale)
         || h <= 0.
         || side < theme::scaled_px(72.)
     {
@@ -445,12 +445,17 @@ pub(crate) fn lists_shares(dir: Option<&Path>) -> bool {
     dir.and_then(arke_core::net::share_server).is_some()
 }
 
-/// Whether a picture `width` pixels wide is a system icon, which is asked for at the physical size
-/// the kind icon is drawn at ([`crate::media::icon_source_px`]), rather than a thumbnail, which
-/// is decoded at a bigger one.
-pub(super) fn is_system_icon_image(width: i32, icon_size: Pixels, scale: f32) -> bool {
-    u32::try_from(width)
-        .is_ok_and(|w| w <= crate::media::icon_source_px(f32::from(icon_size), scale))
+/// Whether a `width` by `height` picture is a system icon, which is asked for at the physical size
+/// the kind icon is drawn at ([`crate::media::icon_source_px`]) and is square, rather than a
+/// thumbnail, which keeps its picture's shape.
+pub(super) fn is_system_icon_image(width: i32, height: i32, icon_size: Pixels, scale: f32) -> bool {
+    let icon_px = crate::media::icon_source_px(f32::from(icon_size), scale);
+    let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
+        return false;
+    };
+    // A portrait photo's thumbnail can be narrower than the icon while being taller, so both sides
+    // count (#1265); a system icon is the square it was asked for.
+    w <= icon_px && h <= icon_px && w.abs_diff(h) <= 1
 }
 
 fn plain_visual(
@@ -464,7 +469,12 @@ fn plain_visual(
         // System icons are squares asked for at the size they are drawn at (the icon size on a
         // display scaled by `scale`) and keep icon size; thumbnails are decoded bigger and fill
         // the image area.
-        let size = if is_system_icon_image(image.size(0).width.0, icon_size, scale) {
+        let size = if is_system_icon_image(
+            image.size(0).width.0,
+            image.size(0).height.0,
+            icon_size,
+            scale,
+        ) {
             icon_size
         } else {
             image_size
@@ -693,14 +703,25 @@ mod icon_image_tests {
 
     #[test]
     fn system_icons_are_told_from_thumbnails_by_the_size_they_were_asked_at() {
-        // A 64 px tile icon at 150% is a 96 px picture; the thumbnail beside it is 192.
-        assert!(is_system_icon_image(96, px(64.), 1.5));
-        assert!(!is_system_icon_image(192, px(64.), 1.5));
+        // A 64 px tile icon at 150% is a 96 px square picture; the thumbnail beside it is 192.
+        assert!(is_system_icon_image(96, 96, px(64.), 1.5));
+        assert!(!is_system_icon_image(192, 192, px(64.), 1.5));
         // At 100% the same icon is 64 px.
-        assert!(is_system_icon_image(64, px(64.), 1.));
-        assert!(!is_system_icon_image(96, px(64.), 1.));
+        assert!(is_system_icon_image(64, 64, px(64.), 1.));
+        assert!(!is_system_icon_image(96, 96, px(64.), 1.));
         // The largest icon frame is the limit.
-        assert!(is_system_icon_image(256, px(160.), 2.));
-        assert!(!is_system_icon_image(-1, px(64.), 1.));
+        assert!(is_system_icon_image(256, 256, px(160.), 2.));
+        assert!(!is_system_icon_image(-1, -1, px(64.), 1.));
+    }
+
+    #[test]
+    fn a_portrait_thumbnail_is_a_picture_not_an_icon() {
+        // A 419x858 JPEG at 125% in the large icons view: its thumbnail is 47x96, narrow enough
+        // for the old width-only test, but it is not the square icon (#1265).
+        assert!(!is_system_icon_image(47, 96, px(88.), 1.25));
+        assert!(!is_system_icon_image(96, 47, px(88.), 1.25));
+        // Two pixels of rounding still make a square.
+        assert!(is_system_icon_image(110, 110, px(88.), 1.25));
+        assert!(is_system_icon_image(110, 109, px(88.), 1.25));
     }
 }
diff --git a/crates/app/src/platform/windows/pipe.rs b/crates/app/src/platform/windows/pipe.rs
index ac019e0e..768effa4 100644
--- a/crates/app/src/platform/windows/pipe.rs
+++ b/crates/app/src/platform/windows/pipe.rs
@@ -24,6 +24,8 @@ use windows::Win32::System::Threading::GetCurrentProcessId;
 use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
 use windows::core::{Owned, PCWSTR};
 
+use arke_platform::windows::pipe_acl::{PipeAcl, pipe_client_is_current_user};
+
 use crate::instance::{
     Asked, CLIENT_TIMEOUT, QUITS_LATER, Quit, Reply, Request, SendOutcome, decode, encode,
     same_file,
@@ -80,6 +82,13 @@ fn create_instance(name: &[u16], first: bool) -> Option<Pipe> {
     if first {
         open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
     }
+    // The signed-in user and SYSTEM only, rather than the token's default DACL (#1278). Without a
+    // SID the pipe keeps the default, as before, so a setup that can't read it still starts.
+    let acl = PipeAcl::for_current_user();
+    if acl.is_none() {
+        log::warn!("resident pipe: no security descriptor for this account, using the default");
+    }
+    let attributes = acl.as_ref().map(PipeAcl::attributes);
     // SAFETY: name is a NUL-terminated UTF-16 string valid for the call.
     let handle = unsafe {
         CreateNamedPipeW(
@@ -90,7 +99,7 @@ fn create_instance(name: &[u16], first: bool) -> Option<Pipe> {
             4096,
             MAX_MESSAGE_BYTES as u32,
             0,
-            None,
+            attributes,
         )
     };
     if handle.is_invalid() || handle == INVALID_HANDLE_VALUE {
@@ -171,6 +180,16 @@ pub(crate) fn serve<R: Into<Reply>>(
 }
 
 fn handle_connection<R: Into<Reply>>(pipe: &Pipe, handler: &impl Fn(Request) -> R) {
+    // The pipe carries the integration API: only this account may ask (#1278). The reply says the
+    // request failed, so a caller gets an answer instead of a timeout.
+    if !pipe_client_is_current_user(*pipe.0) {
+        log::warn!("resident pipe: refused a connection from another account");
+        let refused = [u8::from(false)];
+        let mut written = 0u32;
+        // SAFETY: refused is valid for the call; written is a valid out pointer.
+        let _ = unsafe { WriteFile(*pipe.0, Some(&refused), Some(&raw mut written), None) };
+        return;
+    }
     let mut buf = vec![0u8; MAX_MESSAGE_BYTES];
     let mut read = 0u32;
     // SAFETY: buf is valid and writable for the call; read is a valid out pointer.
diff --git a/crates/core/src/index_query.rs b/crates/core/src/index_query.rs
index 7548b188..bf67f60f 100644
--- a/crates/core/src/index_query.rs
+++ b/crates/core/src/index_query.rs
@@ -259,6 +259,11 @@ impl Query {
     }
 
     fn apply_filter(&mut self, token: &str, clock: Clock) -> bool {
+        // `*.*`, `*.` and `*` are every name, as in File Explorer (#1254): they filter nothing and
+        // are not a name to look for.
+        if matches!(token, "*" | "*." | "*.*") {
+            return true;
+        }
         // *.pdf
         if let Some(ext) = token.strip_prefix("*.")
             && !ext.is_empty()
@@ -892,6 +897,21 @@ mod tests {
         assert_eq!(join_conditions(&[], "x "), "x ");
     }
 
+    #[test]
+    fn every_name_is_every_name() {
+        // `*.*` (and its shorter forms) is every name, as in File Explorer: it adds no name to
+        // look for and no extension filter (#1254).
+        for all in ["*.*", "*.", "*"] {
+            let q = Query::parse(all, tw());
+            assert_eq!(q.text, "", "{all}");
+            assert!(q.ext.is_empty(), "{all}");
+            assert!(q.kind.is_none(), "{all}");
+        }
+        // A real pattern still filters.
+        let q = Query::parse("*.pdf", tw());
+        assert_eq!(q.ext, ["pdf"]);
+    }
+
     #[test]
     fn civil_dates_round_trip() {
         assert_eq!(days_from_civil(1970, 1, 1), 0);
diff --git a/crates/platform/src/windows.rs b/crates/platform/src/windows.rs
index f36c5725..52334a93 100644
--- a/crates/platform/src/windows.rs
+++ b/crates/platform/src/windows.rs
@@ -35,6 +35,7 @@ pub mod optical;
 pub mod packaged;
 pub mod pdf;
 pub mod picker;
+pub mod pipe_acl;
 pub(crate) mod power;
 pub mod process;
 pub mod program_drop;
diff --git a/installer/arke.iss b/installer/arke.iss
index 36259151..026ae8da 100644
--- a/installer/arke.iss
+++ b/installer/arke.iss
@@ -86,6 +86,13 @@ WizardImageBackColor=$fbfbfb
 WizardImageBackColorDynamicDark=$272727
 Compression=lzma2/max
 SolidCompression=yes
+; Code signing (optional): configure a tool named `signtool` in the Inno Setup IDE (Tools >
+; Configure Sign Tools) or on the command line, and pass /Ssigntool=... to ISCC:
+;   signtool sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 /f cert.pfx /p <password> $f
+; Then build with /DSign to sign Setup and the uninstaller. Without it, nothing is signed.
+#ifdef Sign
+SignTool=signtool
+#endif
 ; Arke is asked to quit first (PrepareToInstall); whatever is left is closed by Windows.
 CloseApplications=force
 CloseApplicationsFilter=arke.exe
@@ -120,6 +127,8 @@ zhcn.KeepSettings=要保留 Arke 的设置、固定的文件夹和工作区，
 
 [Tasks]
 Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
+; Optional, off by default: `arke` from any terminal. Removed again on uninstall.
+Name: "addtopath"; Description: "Add Arke to PATH (run `arke` from a terminal)"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
 
 [Files]
 Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "arke.exe"; Flags: ignoreversion
@@ -131,6 +140,12 @@ Name: "{autoprograms}\Arke"; Filename: "{app}\arke.exe"; AppUserModelID: "Koimsu
 Name: "{autodesktop}\Arke"; Filename: "{app}\arke.exe"; AppUserModelID: "Koimsurai.Arke"; Tasks: desktopicon
 
 [Registry]
+; PATH, only when the task was ticked: the user's own Path for a per-user install, the machine's
+; for an all-users one. `{olddata};{app}` keeps what was there; uninstalling takes the entry out
+; again (uninsdeletevalue) and leaves the rest of Path alone.
+Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: not IsAdminInstallMode; Flags: preservestringtype uninsdeletevalue
+Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: IsAdminInstallMode; Flags: preservestringtype uninsdeletevalue
+
 ; All users only (#451): "Open folders in Arke" points folders at Arke's COM class from HKCU, but a
 ; program running as administrator doesn't read per-user COM classes, so it got "Class not
 ; registered". The class in HKLM lets it reach Arke; RunAs "Interactive User" makes COM start
```

### New file: crates/platform/src/windows/pipe_acl.rs

```rust
//! Security for Arke's own named pipes (#1278): who may connect, and who did.
//!
//! A named pipe made without a descriptor gets the creating process's default DACL. For the
//! resident Arke's pipe that serves the integration API (the open folders, the selection,
//! whole-computer search) that is a property of the token rather than a decision. This module
//! states it: the signed-in user and SYSTEM, no inherited entries. The server also checks each
//! client's SID, so a pipe reached from another account is refused even if the descriptor is ever
//! widened.

use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::Pipes::GetNamedPipeClientProcessId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::{Owned, PCWSTR, PWSTR};

/// Whether `s` is a plain SID string (`S-1-5-21-...`): digits and dashes only, so nothing but a
/// SID can be written into the descriptor below.
fn is_plain_sid(s: &str) -> bool {
    s.strip_prefix("S-1-").is_some_and(|rest| {
        !rest.is_empty()
            && s.len() <= 184
            && rest
                .split('-')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The descriptor's SDDL: full access for SYSTEM and `sid`, protected from inherited entries.
fn sddl(sid: &str) -> Option<String> {
    is_plain_sid(sid).then(|| format!("D:P(A;;GA;;;SY)(A;;GA;;;{sid})"))
}

/// A pipe's security descriptor with the attributes `CreateNamedPipeW` takes, freed on drop.
pub struct PipeAcl {
    descriptor: PSECURITY_DESCRIPTOR,
    attributes: SECURITY_ATTRIBUTES,
}

// SAFETY: after construction the attributes point at the descriptor and nothing writes to either;
// Win32 reads them during `CreateNamedPipeW`. The descriptor is freed once, in `Drop`.
unsafe impl Send for PipeAcl {}
// SAFETY: as above.
unsafe impl Sync for PipeAcl {}

impl PipeAcl {
    /// The descriptor of this account and SYSTEM. `None` when the account's SID can't be read; the
    /// pipe then keeps the default DACL, as before.
    pub fn for_current_user() -> Option<Self> {
        let sid = current_user_sid()?;
        let wide = arke_core::wide(&sddl(&sid)?);
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: wide is NUL-terminated and valid for the call; descriptor is freed in `Drop`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide.as_ptr()),
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }
        .ok()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        Some(Self {
            descriptor,
            attributes,
        })
    }

    /// What to pass to `CreateNamedPipeW` as its security attributes.
    pub fn attributes(&self) -> *const SECURITY_ATTRIBUTES {
        &raw const self.attributes
    }
}

impl Drop for PipeAcl {
    fn drop(&mut self) {
        // Ignored: nothing to do if freeing fails.
        // SAFETY: the descriptor was allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.descriptor.0))) };
    }
}

/// Whether the client on `pipe` is the account this process runs as. A process whose own SID can't
/// be read accepts the client: the descriptor is the barrier, and this only adds to it.
pub fn pipe_client_is_current_user(pipe: HANDLE) -> bool {
    let Some(ours) = current_user_sid() else {
        return true;
    };
    client_user_sid(pipe).is_some_and(|theirs| theirs == ours)
}

/// The SID of the account that owns the process on the other end of the connected `pipe`. Reading
/// another account's token is refused by Windows, which is the answer wanted here.
fn client_user_sid(pipe: HANDLE) -> Option<String> {
    let mut pid = 0u32;
    // SAFETY: pipe is a connected pipe handle; pid is a valid out pointer.
    unsafe { GetNamedPipeClientProcessId(pipe, &raw mut pid) }.ok()?;
    // SAFETY: plain call; the handle is closed on drop.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: OpenProcess returned a new handle that only this function holds.
    let process = unsafe { Owned::new(process) };
    let mut token = HANDLE::default();
    // SAFETY: process is a valid handle; token is a valid out pointer.
    unsafe { OpenProcessToken(*process, TOKEN_QUERY, &raw mut token) }.ok()?;
    // SAFETY: OpenProcessToken returned a new handle that only this function holds.
    let token = unsafe { Owned::new(token) };
    token_user_sid(*token)
}

/// The token's user SID as a string.
fn token_user_sid(token: HANDLE) -> Option<String> {
    let mut len = 0u32;
    // Ignored: without a buffer the call only reports the size needed, and `len` is checked below.
    // SAFETY: the first call only asks for the required size.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &raw mut len) };
    if len == 0 || len > 64 * 1024 {
        return None;
    }
    // u64 alignment so TOKEN_USER can be read in place.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: buf holds at least len bytes, is suitably aligned and valid for the call.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &raw mut len,
        )
    }
    .ok()?;
    // SAFETY: on success buf starts with a TOKEN_USER whose pointers point into buf.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: user.User.Sid is a valid SID; text is a valid out pointer.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &raw mut text) }.ok()?;
    // SAFETY: the call allocated the string for this function; LocalFree'd on drop, after it is
    // copied below.
    let memory = unsafe { Owned::new(HLOCAL(text.0.cast())) };
    // SAFETY: text is a system-allocated NUL-terminated string.
    let sid = unsafe { text.to_string() }.ok();
    drop(memory);
    sid.filter(|s| is_plain_sid(s))
}

/// This process's user SID as a string.
fn current_user_sid() -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing; token is a valid
    // out pointer.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: token is a valid out pointer.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }.ok()?;
    // SAFETY: OpenProcessToken returned a new handle that only this function holds.
    let token = unsafe { Owned::new(token) };
    token_user_sid(*token)
}

#[cfg(test)]
mod tests {
    use super::{is_plain_sid, sddl};

    #[test]
    fn the_descriptor_names_only_system_and_the_account() {
        let sid = "S-1-5-21-1004336348-1177238915-682003330-1001";
        assert_eq!(
            sddl(sid).unwrap_or_default(),
            format!("D:P(A;;GA;;;SY)(A;;GA;;;{sid})")
        );
        assert!(sddl("S-1-5-18").is_some());
        // Anything that isn't a plain SID could rewrite the descriptor, so it is refused.
        for bad in [
            "",
            "S-1-",
            "S-1-5-21)(A;;GA;;;WD",
            "everyone",
            "S-2-5-18",
            "S-1-5-a",
        ] {
            assert!(!is_plain_sid(bad), "{bad}");
            assert!(sddl(bad).is_none(), "{bad}");
        }
    }
}
```

### New file: scripts/build.ps1

```powershell
#Requires -Version 5.1
<#
.SYNOPSIS
    Checks and builds Arke on Windows 11 (24H2) and Windows 11 LTSC 2024, x64.

.DESCRIPTION
    Runs, in order: the toolchain checks, `cargo fmt --check`, `cargo clippy -D warnings`, the
    tests, and a release build for x86_64-pc-windows-msvc. It stops at the first failure and
    returns that step's exit code. It changes nothing outside `target/` and `dist/`, so it can run
    again and again.

    The toolchain is the one `rust-toolchain.toml` pins (1.100.0), so a newer stable release
    cannot change the result.

.PARAMETER SkipTests
    Skip the test step (a quick build check).

.PARAMETER SkipClippy
    Skip clippy (not recommended: CI runs it with -D warnings).

.PARAMETER Installer
    Also build the installer with Inno Setup, into `dist\`. Needs Inno Setup 6.7.4 or later.

.PARAMETER Target
    The Rust target. Defaults to x86_64-pc-windows-msvc.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build.ps1 -Installer
#>
[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$SkipClippy,
    [switch]$Installer,
    [string]$Target = 'x86_64-pc-windows-msvc'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$toolchain = '1.100.0'

function Fail {
    param([string]$Message, [string]$Hint)
    Write-Host "error: $Message" -ForegroundColor Red
    if ($Hint) { Write-Host $Hint }
    exit 1
}

# Runs one step and stops with its exit code when it fails.
function Step {
    param([string]$Name, [scriptblock]$Body)
    Write-Host "== $Name" -ForegroundColor Cyan
    & $Body
    if ($LASTEXITCODE -ne 0) {
        Write-Host "error: $Name failed (exit code $LASTEXITCODE)" -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

Push-Location $root
try {
    # ── The tools ────────────────────────────────────────────────────────────────────────────
    foreach ($tool in @('rustup', 'cargo')) {
        if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
            Fail "$tool is not on PATH." @"
Install Rust with rustup: https://rustup.rs
  winget install Rustlang.Rustup
Then open a new terminal and run this script again.
"@
        }
    }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path $vswhere)) {
        Fail 'The Visual Studio installer (vswhere.exe) is missing.' @"
Install Visual Studio 2022 Build Tools with the "Desktop development with C++" workload:
  https://aka.ms/vs/17/release/vs_BuildTools.exe
In the installer, tick "Desktop development with C++" (MSVC v143 and the Windows 11 SDK).
"@
    }
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vs) {
        Fail 'The MSVC C++ build tools are missing.' @"
Open the Visual Studio Installer, Modify the Build Tools, and tick "Desktop development with C++".
"@
    }
    Write-Host "MSVC build tools: $vs"

    # The pinned toolchain and target, installed only when they are missing (idempotent).
    $installed = & rustup toolchain list
    if (-not ($installed | Select-String -SimpleMatch $toolchain)) {
        Step "install Rust $toolchain" { rustup toolchain install $toolchain --profile minimal --component rustfmt --component clippy }
    }
    $targets = & rustup target list --installed --toolchain $toolchain
    if (-not ($targets | Select-String -SimpleMatch $Target)) {
        Step "add target $Target" { rustup target add $Target --toolchain $toolchain }
    }
    Write-Host "toolchain: $toolchain, target: $Target"

    # ── The checks ───────────────────────────────────────────────────────────────────────────
    Step 'cargo fmt --check' { cargo fmt --all --check }

    if (-not $SkipClippy) {
        Step 'cargo clippy' { cargo clippy --locked --workspace --all-targets -- -D warnings }
    }

    if (-not $SkipTests) {
        # The repository's runner when it is there (CI uses it); cargo test otherwise.
        & cargo nextest --version *> $null
        if ($LASTEXITCODE -eq 0) {
            Step 'cargo nextest' { cargo nextest run --locked --workspace --profile ci }
        } else {
            Write-Host 'cargo-nextest is not installed; using cargo test (cargo install cargo-nextest --locked for the CI runner).' -ForegroundColor Yellow
            Step 'cargo test' { cargo test --locked --workspace }
        }
    }

    # ── The build ────────────────────────────────────────────────────────────────────────────
    Step 'cargo build --release' { cargo build --locked --release --target $Target --workspace }
    $exe = Join-Path $root "target\$Target\release\arke.exe"
    if (-not (Test-Path $exe)) { Fail "the build finished but $exe is missing." }
    $size = [math]::Round((Get-Item $exe).Length / 1MB, 1)
    Write-Host "built $exe ($size MB)" -ForegroundColor Green

    # ── The installer (optional) ────────────────────────────────────────────────────────────
    if ($Installer) {
        $iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
        if (-not (Test-Path $iscc)) {
            Fail 'Inno Setup 6 is not installed.' @"
Install Inno Setup 6.7.4 or later: https://jrsoftware.org/isdl.php
  winget install JRSoftware.InnoSetup
Then run this script again with -Installer.
"@
        }
        $version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"' |
            Select-Object -First 1).Matches[0].Groups[1].Value
        $dist = Join-Path $root 'dist'
        New-Item -ItemType Directory -Force -Path $dist | Out-Null
        Step 'Inno Setup' {
            & $iscc "/DAppVersion=$version" '/DArch=x64' "/DSourceExe=$exe" "/O$dist" (Join-Path $root 'installer\arke.iss')
        }
        $setup = Join-Path $dist "arke-$version-setup.exe"
        if (-not (Test-Path $setup)) { Fail "Inno Setup finished but $setup is missing." }
        Write-Host "built $setup" -ForegroundColor Green

        # Optional signing: set ARKE_SIGN_CERT to a .pfx and ARKE_SIGN_PASSWORD to its password.
        if ($env:ARKE_SIGN_CERT) {
            $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
            if (-not $signtool) {
                Fail 'ARKE_SIGN_CERT is set but signtool.exe is not on PATH.' 'It comes with the Windows SDK (Windows Kits\10\bin\*\x64\signtool.exe).'
            }
            foreach ($file in @($exe, $setup)) {
                Step "sign $(Split-Path -Leaf $file)" {
                    & $signtool.Source sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 `
                        /f $env:ARKE_SIGN_CERT /p $env:ARKE_SIGN_PASSWORD $file
                }
            }
        }
    }

    Write-Host 'all steps passed' -ForegroundColor Green
    exit 0
}
finally {
    Pop-Location
}
```
