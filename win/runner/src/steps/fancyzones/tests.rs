//! ## 確かめること
//!
//! 偽の Sys で (Windows の CI でも流れる):
//! - 何も無い PC で設定・カスタムレイアウト・横向きの既定を作り、次の回は揃っている (書かない)
//! - 設定: 値が違えば持つキーだけを書き (ほかのキーの値・順・1 行で末尾に改行なしの形は変えない)、読めなければ 5 回読んでから知らせる
//! - カスタムレイアウト: PC で直した・消したものは残して知らせ、--force で書き換える・足し直す (退避する)。取り込みは PC の名前で選んで repo へ写す
//!   (誤りがあれば何も書かない。PC のファイルは変えない)。案内は worktree を切って --into で取り込み、PR にする手順
//! - 取り込みの --into: その checkout にだけ書き、commit していない変更もそこで確かめる。dotfiles の checkout でない・git の checkout でなければ
//!   何も書かない
//! - あて方: 解像度の決まりで埋め・組を作り・記録する。解像度が変われば前にあてた組を移す。手であてた組は残し、--force で上書きする。縦向きの
//!   組には触らない。ディスプレイは -EncodedCommand で聞く。PowerShell が無い・返りが決めた形でなければ書かない
//! - check と dry-run は何も書かず、カスタムレイアウトの段が足すものを PC にあるものとして見る。FancyZones がオフなら知らせる
//! - 書いた後に更新時刻を進める (touch)
//! - repo の managed.json・custom-layouts.json・layout-rules.json が runner の検証を通る
//! - 本物の Windows PowerShell がディスプレイを聞く本文を流し、決めた形の JSON を返す (Windows の CI)
//! - win/README.md の取り込みの PR の手順が、runner の出す手順と同じ置き場・branch・commit の message を書く

use super::*;
use crate::hooks::parity;
use crate::host::{Groups, parse};
use crate::manifest::Roots;
use crate::process::{Exit, RunResult};
use crate::steps::ps1;
use crate::testutil::{FakeSys, TempDir};

const RUNNER_HOST: &str = "";
const APPLY: Mode = Mode::Apply { force: false };
const FORCE: Mode = Mode::Apply { force: true };

/// 作り物のディスプレイ (モニターの ID・instance・番号・解像度)
#[derive(Clone)]
struct Disp {
    monitor: &'static str,
    instance: &'static str,
    number: u32,
    width: u32,
    height: u32,
}

const MON_A: &str = "AAA0001";
const MON_B: &str = "BBB0002";
const MON_C: &str = "CCC0003";
const INST_A: &str = "4&11111111&0&UID101";
const INST_B: &str = "4&22222222&0&UID202";
const INST_C: &str = "4&33333333&0&UID303";
const VD1: &str = "{11111111-1111-1111-1111-111111111111}";
const VD2: &str = "{22222222-2222-2222-2222-222222222222}";
const UUID_4K: &str = "{67070A77-52EC-4EC3-9F63-DF5E58CD4400}";
const UUID_1080: &str = "{E389FFDC-3BDD-48CB-B448-0672774C5997}";
const UUID_MINE: &str = "{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}";

fn disp(
    monitor: &'static str,
    instance: &'static str,
    number: u32,
    width: u32,
    height: u32,
) -> Disp {
    Disp {
        monitor,
        instance,
        number,
        width,
        height,
    }
}

/// PowerShell の返り (Windows PowerShell 5.1 の ConvertTo-Json -Compress の形)
fn displays_json(ds: &[Disp], vds: &[&str]) -> String {
    let d: Vec<String> = ds
        .iter()
        .map(|d| {
            format!(
                r#"{{"device":"\\\\.\\DISPLAY{}","id":"\\\\?\\DISPLAY#{}#{}#{{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}}","width":{},"height":{}}}"#,
                d.number, d.monitor, d.instance, d.width, d.height
            )
        })
        .collect();
    let v: Vec<String> = vds.iter().map(|x| format!("\"{x}\"")).collect();
    format!(
        r#"{{"displays":[{}],"desktops":[{}]}}"#,
        d.join(","),
        v.join(",")
    )
}

/// 組 1 つ (PowerToys の形の object)
fn group(monitor: &str, instance: &str, number: u32, serial: &str, vd: &str, layout: &str) -> Jv {
    Jv::parse(&format!(
        r#"{{"device":{{"monitor":"{monitor}","monitor-instance":"{instance}","monitor-number":{number},"serial-number":"{serial}","virtual-desktop":"{vd}"}},"applied-layout":{layout}}}"#
    ))
    .unwrap()
}

fn template(t: &str) -> String {
    format!(
        r#"{{"uuid":"{{00000000-0000-0000-0000-000000000000}}","type":"{t}","show-spacing":true,"spacing":16,"zone-count":3,"sensitivity-radius":20}}"#
    )
}

fn custom(uuid: &str, zones: usize) -> String {
    format!(
        r#"{{"uuid":"{uuid}","type":"custom","show-spacing":false,"spacing":0,"zone-count":{zones},"sensitivity-radius":20}}"#
    )
}

fn applied(groups: Vec<Jv>) -> String {
    pt_form(&Jv::Object(vec![(
        "applied-layouts".into(),
        Jv::Array(groups),
    )]))
}

/// PC のエディターが作ったレイアウト (repo に無い)
fn my_layout() -> Jv {
    Jv::parse(&format!(
        r#"{{"uuid":"{UUID_MINE}","name":"mine","type":"canvas","info":{{"ref-width":1920,"ref-height":1080,"zones":[{{"X":0,"Y":0,"width":960,"height":1080}}],"sensitivity-radius":20}}}}"#
    ))
    .unwrap()
}

const FZ_SETTINGS: &str = r##"{"properties":{"fancyzones_shiftDrag":{"value":true},"fancyzones_overrideSnapHotkeys":{"value":false},"fancyzones_zoneHighlightColor":{"value":"#0078D7"},"fancyzones_highlight_opacity":{"value":50}},"name":"FancyZones","version":"1.0"}"##;

struct Env {
    t: TempDir,
}

impl Env {
    /// repo のファイル (本物の managed.json・custom-layouts.json・layout-rules.json の写し)。PC には何も無い
    fn new() -> Env {
        let e = Env {
            t: TempDir::new("fancyzones"),
        };
        for rel in [MANAGED_REL, LAYOUTS_REL, RULES_REL] {
            let p = e.repo_file(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::copy(parity::repo_file(rel), &p).unwrap();
        }
        e
    }

    fn root(&self) -> &Path {
        self.t.path()
    }

    fn repo_file(&self, rel: &str) -> PathBuf {
        join_segments(&self.root().join("repo"), rel)
    }

    fn fz(&self, name: &str) -> PathBuf {
        join_segments(
            &Roots::from_home(&self.root().join("win")).local_app_data,
            FZ_REL,
        )
        .join(name)
    }

    fn global(&self) -> PathBuf {
        join_segments(
            &Roots::from_home(&self.root().join("win")).local_app_data,
            GLOBAL_REL,
        )
    }

    fn state(&self) -> PathBuf {
        self.root().join("state")
    }

    fn put(&self, p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    fn read(&self, p: &Path) -> Option<String> {
        std::fs::read_to_string(p).ok()
    }

    fn doc(&self, p: &Path) -> Jv {
        Jv::parse(&self.read(p).unwrap()).unwrap()
    }

    fn backups(&self, base: &Path) -> usize {
        std::fs::read_dir(join_segments(base, BACKUP_REL))
            .map(|d| d.count())
            .unwrap_or(0)
    }

    /// runner の手順を流す。`displays` は PowerShell の返り (None なら PowerShell が無い)
    fn run(&self, mode: Mode, displays: Option<&str>) -> (Vec<Outcome>, String, FakeSys) {
        let out_json = displays.map(str::to_string);
        let mut sys = FakeSys::new(move |c| {
            if ps1::decode_command(c).is_some() {
                RunResult {
                    exit: Exit::Code(0),
                    output: out_json.iter().cloned().collect(),
                }
            } else {
                // git diff --no-index
                RunResult {
                    exit: Exit::Code(1),
                    output: vec![],
                }
            }
        })
        .with_program("git", "/fake/git");
        if displays.is_some() {
            sys = sys.with_program("powershell", "/fake/powershell");
        }
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: self.root().join("repo"),
                roots: Roots::from_home(&self.root().join("win")),
                state_dir: self.state(),
                host: parse(
                    RUNNER_HOST,
                    Path::new("h.toml"),
                    Groups::embedded().unwrap(),
                )
                .unwrap(),
                sys: &sys,
                out: &mut out,
            };
            FancyZones.run(&mut ctx, mode)
        };
        (rows, String::from_utf8(out).unwrap(), sys)
    }

    fn kinds(rows: &[Outcome]) -> Vec<Kind> {
        rows.iter().map(|r| r.kind).collect()
    }

    /// 取り込みを流す (git はいつも 0 で何も出さない = commit していない変更が無い)。`into` は `--into` の書き先
    fn import(&self, names: &[&str], into: Option<&Path>) -> (Outcome, String, FakeSys) {
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(0),
            output: vec![],
        })
        .with_program("git", "/fake/git");
        let mut out = Vec::new();
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let o = {
            let mut ctx = Ctx {
                repo: self.root().join("repo"),
                roots: Roots::from_home(&self.root().join("win")),
                state_dir: self.state(),
                host: parse(
                    RUNNER_HOST,
                    Path::new("h.toml"),
                    Groups::embedded().unwrap(),
                )
                .unwrap(),
                sys: &sys,
                out: &mut out,
            };
            import(&mut ctx, &names, into)
        };
        (o, String::from_utf8(out).unwrap(), sys)
    }
}

fn two_displays() -> String {
    displays_json(
        &[
            disp(MON_A, INST_A, 1, 3840, 2160),
            disp(MON_B, INST_B, 2, 1920, 1080),
        ],
        &[VD1, VD2],
    )
}

#[test]
fn creates_everything_on_a_fresh_pc_then_stays_same() {
    let e = Env::new();
    let (rows, out, _) = e.run(APPLY, Some(&two_displays()));
    assert!(rows.iter().all(|r| r.kind == Kind::Ok), "{rows:?}\n{out}");
    assert_eq!(
        e.read(&e.fz("settings.json")).unwrap(),
        r#"{"properties":{"fancyzones_overrideSnapHotkeys":{"value":true}},"name":"FancyZones","version":"1.0"}"#
    );
    let layouts = e.read(&e.fz("custom-layouts.json")).unwrap();
    // repo のファイルは PowerToys の形なので、そのまま同じバイト列になる
    assert_eq!(layouts, e.read(&e.repo_file(LAYOUTS_REL)).unwrap());
    assert!(!layouts.ends_with('\n'));
    let dl = e.doc(&e.fz("default-layouts.json"));
    assert_eq!(
        dl.compact(),
        format!(
            r#"{{"default-layouts":[{{"monitor-configuration":"horizontal","layout":{{"uuid":"{UUID_1080}","type":"custom","show-spacing":false,"spacing":0,"zone-count":0,"sensitivity-radius":0}}}}]}}"#
        )
    );
    // applied-layouts.json が無いので、あて方の段は何もしない (PowerShell も呼ばない)
    assert!(!out.contains("ディスプレイへのあて方"), "{out}");
    assert!(e.state().join(RECORD_FILE).exists());
    assert_eq!(e.backups(&e.state()), 0);

    let snapshot: Vec<Option<String>> = [
        "settings.json",
        "custom-layouts.json",
        "default-layouts.json",
    ]
    .iter()
    .map(|n| e.read(&e.fz(n)))
    .collect();
    let (rows, out, _) = e.run(APPLY, Some(&two_displays()));
    assert!(rows.iter().all(|r| r.kind == Kind::Ok), "{rows:?}");
    assert!(
        out.contains("FancyZones の設定は揃っています (持つキー 1 件)。"),
        "{out}"
    );
    assert!(
        out.contains("カスタムレイアウトは揃っています (dotfiles のもの 2 件)"),
        "{out}"
    );
    assert!(
        out.contains("横向きの既定のレイアウトは揃っています (1080p)"),
        "{out}"
    );
    let again: Vec<Option<String>> = [
        "settings.json",
        "custom-layouts.json",
        "default-layouts.json",
    ]
    .iter()
    .map(|n| e.read(&e.fz(n)))
    .collect();
    assert_eq!(snapshot, again);
}

#[test]
fn settings_keep_other_keys_and_order() {
    let e = Env::new();
    e.put(&e.fz("settings.json"), FZ_SETTINGS);
    let (rows, out, _) = e.run(Mode::Check, None);
    assert_eq!(rows[0].kind, Kind::Fix, "{out}");
    assert!(
        out.contains("fancyzones_overrideSnapHotkeys.value false → true"),
        "{out}"
    );
    assert_eq!(e.read(&e.fz("settings.json")).unwrap(), FZ_SETTINGS);
    let (rows, out, _) = e.run(APPLY, None);
    assert_eq!(rows[0].kind, Kind::Ok, "{out}");
    assert!(out.contains("FancyZones の設定を dotfiles の値へ戻しました: properties.fancyzones_overrideSnapHotkeys.value false → true"), "{out}");
    assert_eq!(
        e.read(&e.fz("settings.json")).unwrap(),
        FZ_SETTINGS.replace(
            r#""fancyzones_overrideSnapHotkeys":{"value":false}"#,
            r#""fancyzones_overrideSnapHotkeys":{"value":true}"#
        )
    );
    // 読めない: 5 回読んでから知らせ、書かない
    e.put(&e.fz("settings.json"), "");
    let (rows, out, sys) = e.run(APPLY, None);
    assert_eq!(rows[0].kind, Kind::Failed, "{out}");
    assert_eq!(sys.sleeps.borrow().len(), 5);
    assert_eq!(e.read(&e.fz("settings.json")).unwrap(), "");
}

#[test]
fn layouts_kept_force_and_import() {
    let e = Env::new();
    e.run(APPLY, None);
    // PC のエディターで 1080p を直した: 書き換えずに知らせる
    let mut pc = e.doc(&e.fz("custom-layouts.json"));
    let mut list = pc
        .get("custom-layouts")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    list[1].set("name", Jv::from("1080p-mine"));
    list.push(my_layout());
    pc.set("custom-layouts", Jv::Array(list));
    let edited = pt_form(&pc);
    e.put(&e.fz("custom-layouts.json"), &edited);
    let (rows, out, _) = e.run(APPLY, None);
    assert!(Env::kinds(&rows).contains(&Kind::Manual), "{rows:?}\n{out}");
    assert!(out.contains("1080p: PC のエディターで直されています (前に足した中身と違う) (PC での名前は「1080p-mine」)"), "{out}");
    // 取り込みの案内は、worktree を切って --into で取り込み、PR にする手順
    let clone = e.root().join("repo");
    let wt = join_segments(&e.root().join("win"), PR_WORKTREE_REL);
    for want in [
        format!("git -C '{}' fetch origin", clone.display()),
        format!(
            "git -C '{}' worktree add '{}' -b {PR_BRANCH} origin/main",
            clone.display(),
            wt.display()
        ),
        format!(
            "dotfiles import fancyzones '1080p-mine' --into '{}'",
            wt.display()
        ),
        format!("git -C '{}' push -u origin HEAD", wt.display()),
        "gh pr create --fill".to_string(),
        format!(
            "git -C '{}' worktree remove '{}'",
            clone.display(),
            wt.display()
        ),
    ] {
        assert!(out.contains(&want), "{want}\n{out}");
    }
    assert!(!out.contains("commit は自分で"), "{out}");
    let manual = rows.iter().find(|r| r.kind == Kind::Manual).unwrap();
    assert!(
        manual
            .notes
            .iter()
            .any(|n| n.contains("dotfiles import fancyzones '1080p-mine' --into '<worktree>'")),
        "{:?}",
        manual.notes
    );
    assert_eq!(e.read(&e.fz("custom-layouts.json")).unwrap(), edited);
    // --force: repo の中身にする (PC にだけあるものは残す)・退避する
    let (_, out, _) = e.run(FORCE, None);
    assert!(out.contains("1080p: 書き換える (--force)"), "{out}");
    let list = e.doc(&e.fz("custom-layouts.json"));
    let names: Vec<String> = list
        .get("custom-layouts")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.get("name").unwrap().tostring())
        .collect();
    assert_eq!(names, vec!["4k-43inch", "1080p", "mine"]);
    assert_eq!(e.backups(&e.state()), 1);

    // 取り込み: PC のレイアウトを名前で選んで repo へ写す (PC のファイルは変えない)
    let before_pc = e.read(&e.fz("custom-layouts.json"));
    let (o, out, _) = e.import(&["mine", "nothing"], None);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("PC に「nothing」というカスタムレイアウトがありません (PC にあるもの: 4k-43inch、1080p、mine)。"), "{out}");
    assert_eq!(
        e.read(&e.repo_file(LAYOUTS_REL)),
        std::fs::read_to_string(parity::repo_file(LAYOUTS_REL)).ok()
    );
    let (o, out, _) = e.import(&["mine"], None);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("  mine: 足した"), "{out}");
    // --into なしは runner の clone に書き、clone の変更を戻して worktree へ取り込み直す手順を出す
    assert!(out.contains("runner の clone に書きました"), "{out}");
    assert!(
        out.contains(&format!(
            "git -C '{}' restore -- {LAYOUTS_REL}",
            e.root().join("repo").display()
        )),
        "{out}"
    );
    assert!(out.contains("worktree add"), "{out}");
    let repo = e.read(&e.repo_file(LAYOUTS_REL)).unwrap();
    assert!(repo.contains(UUID_MINE) && repo.contains("\r\n") && !repo.ends_with('\n'));
    assert_eq!(e.read(&e.fz("custom-layouts.json")), before_pc);

    // PC で消した (記録はある): 足し直さずに知らせる
    let e = Env::new();
    e.run(APPLY, None);
    let mut pc = e.doc(&e.fz("custom-layouts.json"));
    let mut list = pc
        .get("custom-layouts")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    list.remove(0);
    pc.set("custom-layouts", Jv::Array(list));
    e.put(&e.fz("custom-layouts.json"), &pt_form(&pc));
    let (_, out, _) = e.run(APPLY, None);
    assert!(out.contains("4k-43inch: PC から消えています"), "{out}");
    let (_, out, _) = e.run(FORCE, None);
    assert!(
        out.contains("4k-43inch: 足し直す (--force。PC に無かった)"),
        "{out}"
    );
}

#[test]
fn import_into_writes_only_the_given_checkout() {
    let e = Env::new();
    e.run(APPLY, None);
    let mut pc = e.doc(&e.fz("custom-layouts.json"));
    let mut list = pc
        .get("custom-layouts")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    list.push(my_layout());
    pc.set("custom-layouts", Jv::Array(list));
    e.put(&e.fz("custom-layouts.json"), &pt_form(&pc));
    let clone_before = e.read(&e.repo_file(LAYOUTS_REL));
    // worktree (runner の clone とは別の checkout)
    let wt = e.root().join("wt");
    let wt_file = join_segments(&wt, LAYOUTS_REL);
    e.put(&wt_file, &e.read(&e.repo_file(LAYOUTS_REL)).unwrap());
    let (o, out, sys) = e.import(&["mine"], Some(&wt));
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("  mine: 足した"), "{out}");
    assert!(e.read(&wt_file).unwrap().contains(UUID_MINE));
    // runner の clone は書かない
    assert_eq!(e.read(&e.repo_file(LAYOUTS_REL)), clone_before);
    // commit していない変更は worktree で確かめる
    let w = wt.display().to_string();
    assert!(
        sys.call_args().iter().any(|a| a.contains(&w)
            && a.contains(&format!(
                "status --porcelain --untracked-files=normal -- {LAYOUTS_REL}"
            ))),
        "{:?}",
        sys.call_args()
    );
    // 案内は worktree での commit・push・PR と、merge の後の片付け
    for want in [
        format!("git -C '{w}' diff -- {LAYOUTS_REL}"),
        format!("git -C '{w}' push -u origin HEAD"),
        format!("Push-Location '{w}'; gh pr create --fill"),
        format!(
            "git -C '{}' worktree remove '{w}'",
            e.root().join("repo").display()
        ),
    ] {
        assert!(out.contains(&want), "{want}\n{out}");
    }
    assert!(!out.contains("runner の clone に書きました"), "{out}");

    // dotfiles の checkout でない (custom-layouts.json が無い): 何も書かずに止まる
    let empty = e.root().join("not-a-checkout");
    std::fs::create_dir_all(&empty).unwrap();
    let (o, out, sys) = e.import(&["mine"], Some(&empty));
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("dotfiles の checkout ではないか"), "{out}");
    assert!(!join_segments(&empty, LAYOUTS_REL).exists());
    assert!(sys.call_args().is_empty(), "{:?}", sys.call_args());
    assert_eq!(e.read(&e.repo_file(LAYOUTS_REL)), clone_before);

    // git の checkout でない (git status が落ちる): 何も書かずに止まる
    let before_wt = e.read(&wt_file);
    let sys = FakeSys::new(|_| RunResult {
        exit: Exit::Code(128),
        output: vec!["fatal: not a git repository".to_string()],
    })
    .with_program("git", "/fake/git");
    let mut buf = Vec::new();
    let o = {
        let mut ctx = Ctx {
            repo: e.root().join("repo"),
            roots: Roots::from_home(&e.root().join("win")),
            state_dir: e.state(),
            host: parse(
                RUNNER_HOST,
                Path::new("h.toml"),
                Groups::embedded().unwrap(),
            )
            .unwrap(),
            sys: &sys,
            out: &mut buf,
        };
        import(&mut ctx, &["mine".to_string()], Some(&wt))
    };
    assert_eq!(o.kind, Kind::Failed);
    assert_eq!(e.read(&wt_file), before_wt);
}

/// win/README.md の「カスタムレイアウト」の PR の手順は、runner が ⚠ に出す手順と同じ worktree の置き場・branch・commit の message を書く
#[test]
fn readme_pr_steps_match_the_runner() {
    let readme = std::fs::read_to_string(parity::repo_file("win/README.md")).unwrap();
    let wt = format!("$HOME\\{}", PR_WORKTREE_REL.replace('/', "\\"));
    for want in [
        format!("$wt = \"{wt}\""),
        format!("git -C $clone worktree add $wt -b {PR_BRANCH} origin/main"),
        format!("git -C $wt commit -m '{PR_COMMIT_MESSAGE}' -- {LAYOUTS_REL}"),
        "git -C $wt push -u origin HEAD".to_string(),
        "Push-Location $wt; gh pr create --fill; Pop-Location".to_string(),
        "git -C $clone worktree remove $wt".to_string(),
    ] {
        assert!(readme.contains(&want), "win/README.md に無い: {want}");
    }
}

#[test]
fn assigns_layouts_by_resolution_and_creates_groups() {
    let e = Env::new();
    e.run(APPLY, None);
    e.put(
        &e.fz("applied-layouts.json"),
        &applied(vec![
            group(MON_A, INST_A, 1, "0", VD1, &template("priority-grid")),
            group(MON_B, INST_B, 2, "0", VD1, &template("grid")),
            group(MON_C, INST_C, 3, "0", VD1, &template("grid")),
        ]),
    );
    let shows = displays_json(
        &[
            disp(MON_A, INST_A, 1, 3840, 2160),
            disp(MON_B, INST_B, 2, 1920, 1080),
            disp(MON_C, INST_C, 3, 1080, 1920),
        ],
        &[VD1, VD2],
    );
    let (rows, out, sys) = e.run(Mode::Check, Some(&shows));
    assert!(Env::kinds(&rows).contains(&Kind::Fix), "{rows:?}\n{out}");
    assert!(
        out.contains(
            "AAA0001 (UID101)・3840x2160・仮想デスクトップ 11111111: priority-grid → 4k-43inch"
        ),
        "{out}"
    );
    assert!(
        out.contains("AAA0001 (UID101)・3840x2160・仮想デスクトップ 22222222: 組なし → 4k-43inch"),
        "{out}"
    );
    assert!(
        out.contains("BBB0002 (UID202)・1920x1080・仮想デスクトップ 22222222: 組なし → 1080p"),
        "{out}"
    );
    assert!(
        out.contains("つながっていない・縦向きのディスプレイの組 (1 組) には触りません。"),
        "{out}"
    );
    assert!(!e.state().join(ASSIGNED_FILE).exists());
    // ディスプレイは -EncodedCommand で聞く (本文は WSL と同じ)
    let body = sys
        .calls
        .borrow()
        .iter()
        .find_map(ps1::decode_command)
        .unwrap();
    assert_eq!(body, assign::PS_BODY);

    let (rows, out, _) = e.run(APPLY, Some(&shows));
    assert!(rows.iter().all(|r| r.kind == Kind::Ok), "{rows:?}\n{out}");
    let apl = e.doc(&e.fz("applied-layouts.json"));
    let groups = apl.get("applied-layouts").unwrap().as_array().unwrap();
    assert_eq!(groups.len(), 5);
    assert_eq!(
        groups[0].get("applied-layout").unwrap().compact(),
        custom(UUID_4K, 7).replace(' ', "")
    );
    assert_eq!(
        groups[2].get("applied-layout").unwrap().compact(),
        template("grid")
    );
    let created = &groups[3];
    assert_eq!(
        created.get("device").unwrap().compact(),
        format!(
            r#"{{"monitor":"{MON_A}","monitor-instance":"{INST_A}","monitor-number":1,"serial-number":"0","virtual-desktop":"{VD2}"}}"#
        )
    );
    let rec = e.doc(&e.state().join(ASSIGNED_FILE));
    assert_eq!(
        rec.get("assignments").unwrap().as_object().unwrap().len(),
        4,
        "{}",
        rec.compact()
    );
    assert!(!rec.compact().contains("serial"));
    let (_, out, _) = e.run(APPLY, Some(&shows));
    assert!(out.contains("FancyZones のディスプレイへのあて方は揃っています (決まりのレイアウトの組 4 組。つながっていない・縦向きのディスプレイの組 1 組には触りません)。"), "{out}");

    // 解像度が変わった: 前にあてた組を新しい目標へ移す
    let lower = displays_json(
        &[
            disp(MON_A, INST_A, 1, 2560, 1440),
            disp(MON_B, INST_B, 2, 1920, 1080),
        ],
        &[VD1, VD2],
    );
    let (_, out, _) = e.run(APPLY, Some(&lower));
    assert!(out.contains("AAA0001 (UID101)・2560x1440・仮想デスクトップ 11111111: 4k-43inch → 1080p (前に決まりであてたもの)"), "{out}");
    // 手であてた組は残し、--force で上書きする
    let mut apl = e.doc(&e.fz("applied-layouts.json"));
    let mut groups = apl
        .get("applied-layouts")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    groups[1].set("applied-layout", Jv::parse(&template("blank")).unwrap());
    apl.set("applied-layouts", Jv::Array(groups));
    e.put(&e.fz("applied-layouts.json"), &pt_form(&apl));
    let (rows, out, _) = e.run(APPLY, Some(&lower));
    assert!(
        out.contains("手であてたカスタムレイアウト・blank の組 (1 組) は残しました"),
        "{out}"
    );
    assert!(rows.iter().all(|r| r.kind == Kind::Ok), "{rows:?}");
    let (_, out, _) = e.run(FORCE, Some(&lower));
    assert!(
        out.contains(
            "BBB0002 (UID202)・1920x1080・仮想デスクトップ 11111111: blank → 1080p (--force)"
        ),
        "{out}"
    );
}

#[test]
fn powershell_failures_write_nothing() {
    let e = Env::new();
    e.run(APPLY, None);
    let apl = applied(vec![group(MON_A, INST_A, 1, "0", VD1, &template("grid"))]);
    e.put(&e.fz("applied-layouts.json"), &apl);
    // PowerShell が無い
    let (rows, out, _) = e.run(APPLY, None);
    assert!(Env::kinds(&rows).contains(&Kind::Failed), "{out}");
    assert_eq!(e.read(&e.fz("applied-layouts.json")).unwrap(), apl);
    // 決めた形の JSON でない
    let (rows, out, _) = e.run(APPLY, Some("{\"displays\":1}"));
    assert!(Env::kinds(&rows).contains(&Kind::Failed), "{out}");
    assert!(out.contains("決めた形の JSON ではありません"), "{out}");
    assert_eq!(e.read(&e.fz("applied-layouts.json")).unwrap(), apl);
}

#[test]
fn reports_fancyzones_off() {
    let e = Env::new();
    e.put(
        &e.global(),
        r#"{"startup":true,"enabled":{"Keyboard Manager":true,"FancyZones":false},"run_elevated":false}"#,
    );
    let (rows, out, _) = e.run(Mode::DryRun { force: false }, None);
    assert_eq!(rows.last().unwrap().kind, Kind::Manual, "{out}");
    assert!(out.contains("FancyZones がオフなので"), "{out}");
    assert!(!e.fz("settings.json").exists());
    // dry-run は何も書かない
    assert!(!e.fz("custom-layouts.json").exists() && !e.state().exists());
}

/// 書いた後に更新時刻を今にする (FancyZones は LastWriteTime の変更しか見ない)
#[test]
fn touch_moves_the_write_time() {
    let e = Env::new();
    let p = e.fz("settings.json");
    e.put(&p, "{}");
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(old)
        .unwrap();
    touch(&p).unwrap();
    let now = std::fs::metadata(&p).unwrap().modified().unwrap();
    assert!(
        now > old + std::time::Duration::from_secs(3600 * 24 * 365),
        "{now:?}"
    );
    assert!(touch(&e.fz("missing.json")).is_err());
}

/// check も dry-run と同じく、カスタムレイアウトの段が足すレイアウトを PC にあるものとして見る (何も無い PC で、組にあてる・作ると出す)
#[test]
fn check_sees_layouts_it_would_add() {
    let e = Env::new();
    e.put(
        &e.fz("applied-layouts.json"),
        &applied(vec![
            group(MON_A, INST_A, 1, "0", VD1, &template("priority-grid")),
            group(MON_B, INST_B, 2, "0", VD1, &template("priority-grid")),
        ]),
    );
    for mode in [Mode::Check, Mode::DryRun { force: false }] {
        let (rows, out, _) = e.run(mode, Some(&two_displays()));
        assert!(
            rows.iter().all(|r| r.kind != Kind::Manual),
            "{mode:?}: {rows:?}\n{out}"
        );
        assert!(
            out.contains(
                "AAA0001 (UID101)・3840x2160・仮想デスクトップ 11111111: priority-grid → 4k-43inch"
            ),
            "{mode:?}: {out}"
        );
        assert!(out.contains("組なし → 1080p"), "{mode:?}: {out}");
        assert!(!e.fz("custom-layouts.json").exists() && !e.state().exists());
    }
    // 何も足さないなら、check も足りないと出す (PC で消したレイアウト)
    let e = Env::new();
    e.run(APPLY, None);
    let mut pc = e.doc(&e.fz("custom-layouts.json"));
    let mut list = pc
        .get("custom-layouts")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    list.remove(1);
    pc.set("custom-layouts", Jv::Array(list));
    e.put(&e.fz("custom-layouts.json"), &pt_form(&pc));
    let (rows, out, _) = e.run(Mode::Check, Some(&two_displays()));
    assert!(
        rows.iter()
            .any(|r| r.kind == Kind::Manual && r.text.contains("1080p")),
        "{rows:?}\n{out}"
    );
}

/// repo の managed.json・custom-layouts.json・layout-rules.json が runner の検証を通る
#[test]
fn real_repo_files_are_valid() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let at = |rel: &str| join_segments(&repo, rel);
    assert_eq!(
        layouts::managed_problems(&at(MANAGED_REL)),
        Vec::<String>::new()
    );
    assert_eq!(
        layouts::layouts_problems(&at(LAYOUTS_REL)),
        Vec::<String>::new()
    );
    assert_eq!(
        layouts::rules_problems(&at(RULES_REL), &at(LAYOUTS_REL)),
        Vec::<String>::new()
    );
}

/// 本物の Windows PowerShell が、ディスプレイと仮想デスクトップを聞く本文を -EncodedCommand で流し、決めた形の JSON を返す (Windows。読むだけ)
#[cfg(windows)]
#[test]
fn real_powershell_answers_displays() {
    use crate::process::{RealSys, Sys};
    let Some(shell) = RealSys.which("powershell") else {
        return;
    };
    let spec = ps1::encoded_command(shell, assign::PS_BODY, std::time::Duration::from_secs(120))
        .stdout_only();
    let r = RealSys.run(&spec, &mut |_| {});
    assert_eq!(r.exit, Exit::Code(0), "{:?}", r.output);
    let v = Jv::parse(&r.output.join("\n")).unwrap_or_else(|e| panic!("{e}: {:?}", r.output));
    assert!(
        matches!(v.get("displays"), Some(Jv::Array(_))),
        "{}",
        v.compact()
    );
    assert!(
        matches!(v.get("desktops"), Some(Jv::Array(_))),
        "{}",
        v.compact()
    );
}
