//! ## 確かめること (nix/pkgs/pjp-google-ime/test_google_ime.py のケースを、runner だけの試験と、pjp-google-ime との突き合わせに分けたもの)
//!
//! runner だけの試験 (偽の Sys。Windows の CI でも流れる):
//! - config.txtpb が無い・Google 日本語入力が入っていないなら飛ばす。入っているがまだ使っていない (置き先が無い) なら知らせる (Program Files の
//!   64 ビットと x86 のどちらも。exe が無ければ入っていない扱い)
//! - tasklist が無い・失敗するなら置かない。設定画面が開いていれば置かない。壊れたテキストは行を出して何も置かない
//! - 初めては 2 つとも置いて記録し、taskkill /F /IM で変換サーバーを 1 回落とす。2 回目は同じで落とさない。時刻だけ違う・空の語だけ違うのは同じ扱い
//! - repo 側が進んだら退避して上書きし落とす。画面で変えていたら衝突として diff (- が Windows 側) と解き方を出し、触らない。--force は置き直す。
//!   読めない Windows 側のファイルは衝突
//! - 辞書のテキストが無ければ辞書は飛ばす (Windows 側の辞書は残す)。退避は新しい方から 10 回分
//! - 変換サーバーが動いていない (128) のは成功。落とせなければ印を残し、次の apply が落とし直して消す。印のある回の dry-run・tasklist が使えない回・
//!   取り込みは印に触らず落とさない。印のある回の衝突には古い設定の書き戻しかもしれないと添える
//! - check と dry-run は何も書かず、tasklist も taskkill も打たない。check の行の種類 (置く → missing・上書き → fix・衝突 → manual)
//! - 辞書の衝突は語を出さず辞書ごとの行の数だけ (--show-words なら diff)。TSV に出ない項目だけの違いはそう出す
//! - 取り込み: Windows 側をテキストへ写して記録し、次は同じ。commit していない変更があれば何も書かずに止まる。テキストが変わった repo でだけ commit を
//!   促す (dotfiles は worktree と PR の手順、dotfiles-private は clone で commit)。単語登録の形 (コメントの無い語) の辞書も取り込める
//! - 取り込みの --into: 設定のテキストはその checkout にだけ書き、commit していない変更もそこで確かめる。dotfiles の checkout でなければ何も書かない
//! - 記録が無い check は、apply で記録だけ作ると出し、衝突の解き方 (dotfiles import google-ime・--force) を添える
//! - 記録と印と退避の名前・待つ秒数・置き先・config.txtpb の頭 (google_ime.py と同じ字)
//!
//! pjp-google-ime との突き合わせ (Linux。pjp-google-ime は nix で repo の flake から作る。`DOTFILES_WIN_NIX_PARITY=1` なら作れないと落ちる):
//! - 組み立てたバイト列・digest・テキストへ戻したもの・取り込んだテキストが pjp-google-ime と 1 バイトも違わない (作り物のテキストと、作ったバイナリ。
//!   repo の config.txtpb・keymap.tsv も)

use super::*;
use crate::host::{Groups, parse};
use crate::manifest::Roots;
use crate::process::{RunResult, Sys};
use crate::testutil::TempDir;
use std::sync::{Arc, Mutex};

/// 辞書の正本 (dotfiles-private) を使うホスト (pjpPrivateRepos が on)
const RUNNER_HOST: &str = "[tools]\npjpPrivateRepos = true\nwindowsGh = true\n";
/// 辞書を扱わないホスト (pjpPrivateRepos が off。pollenjp の private な repo を取らない PC など)
const NO_PRIVATE_HOST: &str = "";
const APPLY: Mode = Mode::Apply { force: false };
const FORCE: Mode = Mode::Apply { force: true };
const DRY: Mode = Mode::DryRun { force: false };
const CHECK: Mode = Mode::Check;

// テキスト (WSL の試験と同じ作り物)
const TXTPB: &str = "session_keymap: CUSTOM\npunctuation_method: TOUTEN_KUTEN\n";
const KEYMAP: &str = "status\tkey\tcommand\nDirectInput\tF13\tIMEOn\nPrecomposition\tF13\tIMEOff\n";
const KEYMAP2: &str = "status\tkey\tcommand\nDirectInput\tF13\tIMEOn\nPrecomposition\tF13\tIMEOff\nComposition\tF13\tIMEOff\n";
/// 画面でキー設定を変えた形 (Precomposition の行を消した)
const KEYMAP_GUI: &str = "status\tkey\tcommand\nDirectInput\tF13\tIMEOn\n";
const DICT: &str = "てすと\tテスト\t名詞\t\n";

/// 偽の外のコマンドの振る舞いと、打たれたものの控え。
#[derive(Default)]
struct Fake {
    /// tasklist と taskkill が無い (WSL の interop が無いのに当たる)
    no_interop: bool,
    tool_running: bool,
    tasklist_rc: i32,
    taskkill_rc: i32,
    /// 打たれた tasklist・taskkill (名前と引数)
    calls: Vec<String>,
    /// git が答える `status --porcelain`・`--short` の行 (-C のディレクトリごと)。無いディレクトリは変更なし
    dirty: Vec<(PathBuf, Vec<String>, Vec<String>)>,
    /// git が「checkout ではない」で落ちる
    git_fails: bool,
    /// git の status を打った回数 (`dirty` は `dirty_from` 回目からだけ返す。取り込みの後でだけ変更があるように見せる)
    status_calls: usize,
    dirty_from: usize,
    /// git が stderr に出す warning の行 (stdout だけを読むなら、写しに入らない)
    git_warnings: Vec<String>,
    /// git を打った -C のディレクトリ
    git_dirs: Vec<PathBuf>,
    /// taskkill が出す行
    taskkill_out: Vec<String>,
    env: Vec<(String, String)>,
}

/// 偽の Sys (tasklist・taskkill・git を真似る)。
struct TestSys(Arc<Mutex<Fake>>);

impl Sys for TestSys {
    fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
        let mut f = self.0.lock().unwrap();
        let name = spec.program.to_string_lossy().into_owned();
        let args = spec.args_lossy();
        let (code, out): (i32, Vec<String>) = match name.as_str() {
            "tasklist" => {
                f.calls.push(format!("tasklist {}", args.join(" ")));
                let line = if f.tool_running {
                    "\"GoogleIMEJaTool.exe\",\"4242\",\"Console\",\"3\",\"25,000 K\""
                } else {
                    "情報: 指定された条件に一致するタスクは実行されていません。"
                };
                (f.tasklist_rc, vec![line.to_string()])
            }
            "taskkill" => {
                f.calls.push(format!("taskkill {}", args.join(" ")));
                (f.taskkill_rc, f.taskkill_out.clone())
            }
            "git" => {
                if f.git_fails {
                    (128, vec!["fatal: not a git repository".to_string()])
                } else {
                    let dir = args
                        .iter()
                        .position(|a| a == "-C")
                        .map(|i| PathBuf::from(&args[i + 1]))
                        .unwrap_or_default();
                    f.git_dirs.push(dir.clone());
                    let short = args.iter().any(|a| a == "--short");
                    if args.iter().any(|a| a == "--porcelain") {
                        f.status_calls += 1;
                    }
                    let lines = f
                        .dirty
                        .iter()
                        .find(|(d, _, _)| *d == dir && f.status_calls >= f.dirty_from)
                        .map(|(_, p, s)| if short { s.clone() } else { p.clone() })
                        .unwrap_or_default();
                    // diff --no-index は差の行を返す (中身は試験で見ない)
                    if args.iter().any(|a| a == "diff") {
                        (1, vec!["--- Windows 側/x".to_string()])
                    } else {
                        // stderr の warning は流す口には渡し、stdout だけを読むなら写しに入れない (本物の口と同じ)
                        for w in &f.git_warnings {
                            on_line(w);
                        }
                        let mut out = lines;
                        if !spec.stdout_only {
                            out.extend(f.git_warnings.iter().cloned());
                        }
                        (0, out)
                    }
                }
            }
            other => panic!("打たないはずのコマンド: {other}"),
        };
        for l in &out {
            on_line(l);
        }
        RunResult {
            exit: Exit::Code(code),
            output: out,
        }
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        let f = self.0.lock().unwrap();
        match name {
            "tasklist" | "taskkill" if !f.no_interop => Some(PathBuf::from(name)),
            "git" => Some(PathBuf::from("git")),
            _ => None,
        }
    }

    fn env(&self, name: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap()
            .env
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

/// 偽の PC (repo・dotfiles-private・Windows のホーム・記録の置き場を 1 つの一時ディレクトリに作る)。
struct Pc {
    t: TempDir,
    fake: Arc<Mutex<Fake>>,
    host: &'static str,
}

impl Pc {
    /// `installed` なら置き先 (Google 日本語入力を一度使った) を作る
    fn new(installed: bool) -> Pc {
        let t = TempDir::new("google-ime");
        let pc = Pc {
            t,
            fake: Arc::new(Mutex::new(Fake::default())),
            host: RUNNER_HOST,
        };
        pc.write_config(TXTPB, KEYMAP);
        pc.write_dict("テスト辞書", DICT);
        std::fs::create_dir_all(pc.root().join("win")).unwrap();
        if installed {
            std::fs::create_dir_all(pc.ime()).unwrap();
        }
        pc
    }

    fn root(&self) -> &Path {
        self.t.path()
    }

    fn config_dir(&self) -> PathBuf {
        join_segments(&self.root().join("repo"), CONFIG_REL)
    }

    fn dict_dir(&self) -> PathBuf {
        join_segments(&self.root().join("dotfiles-private"), DICT_REL)
    }

    fn ime(&self) -> PathBuf {
        join_segments(&self.root().join("win"), IME_REL)
    }

    fn state(&self) -> PathBuf {
        self.root().join("state").join(STATE_REL)
    }

    fn record(&self) -> PathBuf {
        self.state().join(RECORD_FILE)
    }

    fn pending(&self) -> bool {
        self.state().join(PENDING_FILE).exists()
    }

    fn write_config(&self, txtpb: &str, keymap: &str) {
        std::fs::create_dir_all(self.config_dir()).unwrap();
        std::fs::write(self.config_dir().join("config.txtpb"), txtpb).unwrap();
        std::fs::write(self.config_dir().join("keymap.tsv"), keymap).unwrap();
    }

    fn write_dict(&self, name: &str, text: &str) {
        std::fs::create_dir_all(self.dict_dir()).unwrap();
        std::fs::write(self.dict_dir().join(format!("{name}.tsv")), text).unwrap();
    }

    /// 公開の辞書 (dotfiles の win/google-japanese-input/dictionaries/)
    fn public_dir(&self) -> PathBuf {
        self.config_dir().join(PUBLIC_DICT_SUB)
    }

    fn write_public(&self, name: &str, text: &str) {
        std::fs::create_dir_all(self.public_dir()).unwrap();
        std::fs::write(self.public_dir().join(format!("{name}.tsv")), text).unwrap();
    }

    /// Windows 側の辞書をテキストに戻したもの
    fn windows_dictionaries(&self) -> BTreeMap<String, String> {
        let bytes = self.win_file(ime::DICTIONARY_DB).unwrap();
        ime::dictionaries_to_tsv(&pb::decode(&pb::STORAGE, &bytes).unwrap()).unwrap()
    }

    fn win_file(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.ime().join(name)).ok()
    }

    /// Windows 側の設定を、`keymap` のキー設定で画面で作ったものにする
    fn put_windows_config(&self, keymap: &str) {
        let c = ime::config_from_text(TXTPB, Some(keymap), None).unwrap();
        std::fs::write(self.ime().join(ime::CONFIG_DB), c.encode()).unwrap();
    }

    /// Windows 側の辞書を、{名前: TSV} から組み立てたものにする
    fn put_windows_dictionaries(&self, pairs: &[(&str, &str)]) {
        let files = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let s = ime::dictionaries_from_tsv(&files).unwrap();
        std::fs::write(self.ime().join(ime::DICTIONARY_DB), s.encode()).unwrap();
    }

    fn kills(&self) -> usize {
        self.fake
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c.starts_with("taskkill"))
            .count()
    }

    fn tasklists(&self) -> usize {
        self.fake
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c.starts_with("tasklist"))
            .count()
    }

    fn backups(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.state().join("backup"))
            .map(|r| {
                r.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    fn ctx_run<T>(&self, f: impl FnOnce(&mut Ctx) -> T) -> (T, String) {
        let sys = TestSys(self.fake.clone());
        let mut out = Vec::new();
        let r = {
            let mut ctx = Ctx {
                repo: self.root().join("repo"),
                roots: Roots::from_home(&self.root().join("win")),
                state_dir: self.root().join("state"),
                host: parse(self.host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
                sys: &sys,
                out: &mut out,
            };
            f(&mut ctx)
        };
        (r, String::from_utf8(out).unwrap())
    }

    fn run(&self, mode: Mode) -> (Outcome, String) {
        self.run_words(mode, false)
    }

    fn run_words(&self, mode: Mode, show_words: bool) -> (Outcome, String) {
        self.ctx_run(|ctx| GoogleIme { show_words }.run(ctx, mode).remove(0))
    }

    fn import(&self) -> (Outcome, String) {
        self.ctx_run(|ctx| import(ctx, None))
    }
}

#[test]
fn skips_when_the_checkout_has_no_config_or_ime_is_not_installed() {
    let pc = Pc::new(true);
    std::fs::remove_file(pc.config_dir().join("config.txtpb")).unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Info, "{out}");
    assert!(out.contains("飛ばします"));
    assert_eq!(pc.tasklists(), 0);

    // 入っていない (置き先も exe も無い。Program Files にディレクトリだけ残っていても入っていない扱い)
    let pc = Pc::new(false);
    let pf = pc.root().join("pf");
    std::fs::create_dir_all(pf.join("Google").join("Google Japanese Input")).unwrap();
    pc.fake
        .lock()
        .unwrap()
        .env
        .push(("ProgramFiles".into(), pf.to_string_lossy().into_owned()));
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Info, "{out}");
    assert!(out.contains("入っていません") && !out.contains("まだ使われていません"));
    assert_eq!(pc.tasklists(), 0);
    assert!(!pc.ime().exists());
}

#[test]
fn installed_but_unused_asks_to_type_once() {
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        let pc = Pc::new(false);
        let pf = pc.root().join("pf");
        let dir = pf.join("Google").join("Google Japanese Input");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(CONVERTER), "exe").unwrap();
        pc.fake
            .lock()
            .unwrap()
            .env
            .push((var.into(), pf.to_string_lossy().into_owned()));
        let (o, out) = pc.run(APPLY);
        assert_eq!(o.kind, Kind::Manual, "{var}: {out}");
        assert!(out.contains("まだ使われていません") && out.contains("一度何か打ってから"));
        assert!(!pc.ime().exists(), "置き先は作らない");
        assert_eq!(pc.tasklists(), 0);
    }
}

#[test]
fn tasklist_missing_or_failing_places_nothing() {
    let pc = Pc::new(true);
    pc.fake.lock().unwrap().no_interop = true;
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("置きません") && pc.win_file(ime::CONFIG_DB).is_none());
    let pc = Pc::new(true);
    pc.fake.lock().unwrap().tasklist_rc = 126;
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("置きません") && pc.win_file(ime::CONFIG_DB).is_none());
    assert!(!pc.record().exists());
}

#[test]
fn open_settings_dialog_stops_before_placing() {
    let pc = Pc::new(true);
    pc.fake.lock().unwrap().tool_running = true;
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert!(out.contains("GoogleIMEJaTool.exe") && out.contains("閉じてから"));
    assert!(pc.win_file(ime::CONFIG_DB).is_none());
    assert_eq!(pc.kills(), 0);
    assert_eq!(
        pc.fake.lock().unwrap().calls[0],
        "tasklist /FI IMAGENAME eq GoogleIMEJaTool.exe /FO CSV /NH"
    );
}

#[test]
fn broken_text_places_nothing_and_names_the_line() {
    let pc = Pc::new(true);
    pc.write_config(TXTPB, &format!("{KEYMAP}Composition\tF13\n"));
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("keymap.tsv:4:") && out.contains("何も置いていません"));
    assert!(pc.win_file(ime::CONFIG_DB).is_none());
    assert_eq!(pc.kills(), 0);
}

#[test]
fn first_apply_places_both_records_and_kills_once_then_stays_same() {
    let pc = Pc::new(true);
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    let config = pc.win_file(ime::CONFIG_DB).unwrap();
    let dict = pc.win_file(ime::DICTIONARY_DB).unwrap();
    assert_eq!(pc.kills(), 1);
    assert_eq!(
        pc.fake.lock().unwrap().calls.last().unwrap(),
        "taskkill /F /IM GoogleIMEJaConverter.exe"
    );
    let record = std::fs::read_to_string(pc.record()).unwrap();
    let want = format!(
        "{{\n  \"config1.db\": \"{}\",\n  \"user_dictionary.db\": \"{}\"\n}}\n",
        ime::digest(Db::Config, &config, "c").unwrap(),
        ime::digest(Db::Dictionary, &dict, "d").unwrap()
    );
    assert_eq!(record, want);
    assert!(!pc.pending());
    assert!(out.contains("置く: ") && out.contains("落としました"));

    // 2 回目: 同じなので何もしない (落とさない)
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(out.matches("同じです: ").count(), 2);
    assert_eq!(pc.kills(), 1);

    // 画面で OK を押しただけ (general_config だけが入った): 同じ扱いで、Windows 側のファイルに触らない
    let mut c = config.clone();
    c.extend([0x0a, 0x02, 0x18, 0x01]);
    std::fs::write(pc.ime().join(ime::CONFIG_DB), &c).unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(pc.win_file(ime::CONFIG_DB).unwrap(), c);
    assert_eq!(pc.kills(), 1);
}

#[test]
fn repo_update_backs_up_and_overwrites_and_gui_change_conflicts() {
    let pc = Pc::new(true);
    pc.run(APPLY);
    // repo 側が進んだ: 退避して上書きし、落とす
    pc.write_config(TXTPB, KEYMAP2);
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("上書き (repo 側が進んだ): "));
    assert_eq!(pc.kills(), 2);
    let backups = pc.backups();
    assert_eq!(backups.len(), 1);
    assert!(
        pc.state()
            .join("backup")
            .join(&backups[0])
            .join(ime::CONFIG_DB)
            .is_file()
    );
    assert!(out.contains("退避しました"));
    // 画面で変えた (記録とも組み立てたものとも違う): 衝突。diff と解き方を出し、触らない
    pc.put_windows_config(KEYMAP_GUI);
    let before = pc.win_file(ime::CONFIG_DB).unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert_eq!(pc.win_file(ime::CONFIG_DB).unwrap(), before);
    assert_eq!(pc.kills(), 2);
    assert!(out.contains("!! 衝突: ") && out.contains("dotfiles import google-ime"));
    // 設定だけの衝突には、辞書の語の diff の出し方を添えない
    assert!(
        !o.notes.iter().any(|n| n.contains("--show-words")),
        "{:?}",
        o.notes
    );
    assert!(out.contains("dotfiles apply --steps google-ime --force"));
    assert!(
        pc.fake
            .lock()
            .unwrap()
            .calls
            .iter()
            .all(|c| !c.contains("diff") || c.contains("Windows 側")),
        "diff は Windows 側と repo を比べる"
    );
    // dry-run: 判定だけ (書かない・落とさない・tasklist も打たない)
    let calls = pc.fake.lock().unwrap().calls.len();
    let (o, out) = pc.run(DRY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert_eq!(pc.fake.lock().unwrap().calls.len(), calls);
    assert_eq!(pc.win_file(ime::CONFIG_DB).unwrap(), before);
    // --force: 衝突でも置き直す
    let (o, out) = pc.run(FORCE);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("上書き (--force): "));
    let t = ime::config_to_text(
        &pb::decode(&pb::CONFIG, &pc.win_file(ime::CONFIG_DB).unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(t.keymap.as_deref(), Some(KEYMAP2));
    assert_eq!(pc.backups().len(), 2);
}

#[test]
fn unreadable_windows_file_is_a_conflict_and_force_replaces_it() {
    let pc = Pc::new(true);
    std::fs::write(pc.ime().join(ime::CONFIG_DB), [0xff, 0xff, 0xff]).unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert!(out.contains("衝突") && out.contains("読めないので diff は出せません"));
    let (o, out) = pc.run(FORCE);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_ne!(pc.win_file(ime::CONFIG_DB).unwrap(), vec![0xff, 0xff, 0xff]);
}

#[test]
fn a_directory_in_place_of_the_file_fails_without_killing() {
    let pc = Pc::new(true);
    std::fs::create_dir_all(pc.ime().join(ime::CONFIG_DB)).unwrap();
    let (o, out) = pc.run(FORCE);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("置けませんでした"));
    assert!(pc.ime().join(ime::CONFIG_DB).is_dir() && pc.kills() == 0 && !pc.pending());
}

#[test]
fn missing_dictionary_texts_skip_the_dictionary_only() {
    let pc = Pc::new(true);
    std::fs::remove_dir_all(pc.root().join("dotfiles-private")).unwrap();
    std::fs::write(pc.ime().join(ime::DICTIONARY_DB), "windows-dictionary").unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert!(out.contains("辞書は飛ばします") && o.text.contains("辞書は飛ばした"));
    assert!(pc.win_file(ime::CONFIG_DB).is_some());
    assert_eq!(
        pc.win_file(ime::DICTIONARY_DB).unwrap(),
        b"windows-dictionary"
    );
}

/// pjpPrivateRepos が off のホストは辞書を扱わない: 辞書の正本が無くても ⚠ にせず (「辞書は飛ばします」も出さない)、設定だけを置き、Windows の
/// 辞書には触らない。取り込みも辞書を書かない (dotfiles-private の clone があっても、辞書のディレクトリを作らない)
#[test]
fn dictionary_is_not_used_without_pjp_private_repos() {
    let mut pc = Pc::new(true);
    pc.host = NO_PRIVATE_HOST;
    std::fs::remove_dir_all(pc.dict_dir()).unwrap();
    std::fs::write(pc.ime().join(ime::DICTIONARY_DB), "windows-dictionary").unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(
        out.contains("辞書は扱いません (pjpPrivateRepos が off。"),
        "{out}"
    );
    assert!(!out.contains("辞書は飛ばします"), "{out}");
    assert!(o.text.contains("(辞書は扱わない)"), "{}", o.text);
    assert!(pc.win_file(ime::CONFIG_DB).is_some());
    assert_eq!(
        pc.win_file(ime::DICTIONARY_DB).unwrap(),
        b"windows-dictionary"
    );
    // check も ⚠ にしない
    let (o, out) = pc.run(CHECK);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    // 取り込みは辞書を書かない (dotfiles-private の clone があっても)
    std::fs::create_dir_all(pc.root().join("dotfiles-private").join(".git")).unwrap();
    let _ = pc.import();
    assert!(!pc.dict_dir().exists());
}

/// 公開の辞書 (作り物)
const PUBLIC: &str = "こうかいのよみ\t公開の単語\t顔文字\t\n";

/// pjpPrivateRepos が on のホスト: 公開の辞書と非公開の辞書を並べて 1 つの user_dictionary.db に組み立て、今と同じ判定で置く
#[test]
fn public_and_private_dictionaries_build_into_one() {
    let pc = Pc::new(true);
    pc.write_public("公開の辞書", PUBLIC);
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    let got = pc.windows_dictionaries();
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        vec!["テスト辞書", "公開の辞書"]
    );
    assert_eq!(got["公開の辞書"], PUBLIC);
    assert_eq!(got["テスト辞書"], DICT);
    // 2 回目は同じ
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(out.matches("同じです: ").count(), 2);
    // 公開の辞書が進んだ: 今までどおり退避して上書きする
    pc.write_public(
        "公開の辞書",
        &format!("{PUBLIC}べつのよみ\t別の単語\t名詞\t\n"),
    );
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("上書き (repo 側が進んだ): "), "{out}");
    assert_eq!(pc.backups().len(), 1);
}

/// 同じ名前 (大文字小文字だけが違うものも) の辞書が公開と非公開の両方にあれば、何も置かずに止める。公開の辞書の TSV の誤りも、非公開と同じに止める
#[test]
fn same_dictionary_name_on_both_sides_stops() {
    for (public, private) in [("テスト辞書", "テスト辞書"), ("Words", "words")] {
        let pc = Pc::new(true);
        pc.write_dict(private, DICT);
        pc.write_public(public, PUBLIC);
        let (o, out) = pc.run(APPLY);
        assert_eq!(o.kind, Kind::Failed, "{out}");
        assert!(
            out.contains("公開の辞書 (")
                && out.contains("の両方にある")
                && out.contains("何も置いていません"),
            "{out}"
        );
        assert!(pc.win_file(ime::CONFIG_DB).is_none() && pc.kills() == 0);
    }
    let pc = Pc::new(true);
    pc.write_public("公開の辞書", "ひみつのよみ\t秘密の単語\tない品詞\n");
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(
        out.contains("公開の辞書.tsv:1: 3 列目の品詞が Mozc に無い"),
        "{out}"
    );
    assert!(!out.contains("ひみつのよみ") && pc.win_file(ime::CONFIG_DB).is_none());
}

/// 取り込みは辞書の名前で書く先を決める: 公開の側に同じ名前 (大文字小文字は見ない) の TSV がある辞書は dotfiles へ、ほか (画面で新しく作った辞書も)
/// は dotfiles-private へ。dotfiles に書いた公開の辞書は、clone の変更を戻す行にも並ぶ
#[test]
fn import_routes_dictionaries_by_name() {
    let pc = Pc::new(true);
    pc.write_public("公開の辞書", PUBLIC);
    pc.write_public("Shared", PUBLIC);
    pc.run(APPLY);
    let added_public = "ついかのよみ\t追加の単語\t名詞\t\n";
    pc.put_windows_dictionaries(&[
        ("テスト辞書", DICT),
        ("公開の辞書", &format!("{PUBLIC}{added_public}")),
        ("shared", PUBLIC),
        ("新しい辞書", added_public),
    ]);
    {
        let mut f = pc.fake.lock().unwrap();
        f.dirty = vec![(
            pc.config_dir(),
            vec![" M dictionaries/公開の辞書.tsv".to_string()],
            Vec::new(),
        )];
        f.dirty_from = 3;
    }
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(
        std::fs::read_to_string(pc.public_dir().join("公開の辞書.tsv")).unwrap(),
        format!("{PUBLIC}{added_public}")
    );
    // 大文字小文字だけを替えた公開の辞書は、公開の側で名前を替える
    assert!(pc.public_dir().join("shared.tsv").is_file());
    assert!(!pc.dict_dir().join("shared.tsv").exists());
    // 新しく作った辞書は非公開の側へ
    assert_eq!(
        std::fs::read_to_string(pc.dict_dir().join("新しい辞書.tsv")).unwrap(),
        added_public
    );
    assert!(!pc.public_dir().join("新しい辞書.tsv").exists());
    assert!(!pc.dict_dir().join("公開の辞書.tsv").exists());
    assert_eq!(
        std::fs::read_to_string(pc.dict_dir().join("テスト辞書.tsv")).unwrap(),
        DICT
    );
    // clone の変更を戻す行には公開の辞書のファイルも並ぶ (取り込みが dotfiles に書いたものとして数える)
    assert!(
        out.lines().any(|l| l.contains(" restore -- ")
            && l.contains(&format!("{CONFIG_REL}/{PUBLIC_DICT_SUB}/公開の辞書.tsv"))),
        "{out}"
    );
    // 記録は Windows 側の digest: 次の apply は同じ
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(out.matches("同じです: ").count(), 2);
}

/// 取り込みが dotfiles のテキストとして数えるのは、設定のテキストと公開の辞書 (dictionaries/) の中だけ
#[test]
fn config_written_counts_public_dictionaries() {
    let pc = Pc::new(true);
    let conf = pc.config_dir();
    let ops = vec![
        ime::FileOp::Write(pc.public_dir().join("a.tsv"), String::new()),
        ime::FileOp::Write(pc.public_dir().join("sub").join("b.tsv"), String::new()),
        ime::FileOp::Write(pc.dict_dir().join("c.tsv"), String::new()),
    ];
    let w = config_written(&conf, &ops);
    assert_eq!(
        w.paths,
        vec![format!("{CONFIG_REL}/{PUBLIC_DICT_SUB}/a.tsv")]
    );
    assert_eq!(w.added, w.paths);
}

/// pjpPrivateRepos が off のホスト: 公開の辞書の語が Windows の辞書に無ければ足すだけにする (消さない・書き換えない)。足す先は同じ名前の辞書で、
/// 無ければ作る。手で作った辞書と語はそのまま残し、衝突の警告は出さない。記録 (deployed.json) に辞書は書かない
#[test]
fn without_private_repos_public_words_are_only_added() {
    let mut pc = Pc::new(true);
    pc.host = NO_PRIVATE_HOST;
    std::fs::remove_dir_all(pc.dict_dir()).unwrap();
    pc.write_public(
        "公開の辞書",
        &format!("{PUBLIC}べつのよみ\t別の単語\t名詞\tめも\n"),
    );

    // Windows に辞書がまだ無い: 辞書を作って足す
    let (o, out) = pc.run(CHECK);
    assert_eq!(o.kind, Kind::Missing, "{out}");
    assert!(
        out.contains("apply で公開の辞書の語を 2 語足す (辞書「公開の辞書」を作る): "),
        "{out}"
    );
    assert!(pc.win_file(ime::DICTIONARY_DB).is_none());
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(
        out.contains("非公開の辞書は扱いません (pjpPrivateRepos が off。")
            && out.contains("公開の辞書の語を 2 語足した (辞書「公開の辞書」を作った): ")
            && o.text
                .contains("足す語 2 (作る辞書 1) (辞書は公開の語を足すだけ)"),
        "{out}\n{}",
        o.text
    );
    assert_eq!(pc.kills(), 1);
    let got = pc.windows_dictionaries();
    assert_eq!(got.keys().collect::<Vec<_>>(), vec!["公開の辞書"]);
    let record = std::fs::read_to_string(pc.record()).unwrap();
    assert!(!record.contains(ime::DICTIONARY_DB), "{record}");

    // 2 回目: どれもあるので書かず、落とさない
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(
        out.contains("公開の辞書の語はどれも Windows の辞書にあります"),
        "{out}"
    );
    assert_eq!(pc.kills(), 1);

    // 手で作った辞書と語・コメントを替えた公開の語は残し、無い語だけを足す
    let hand = "てのよみ\t手の単語\t名詞\t\n";
    pc.put_windows_dictionaries(&[
        ("手の辞書", hand),
        (
            "公開の辞書",
            &format!("{hand}べつのよみ\t別の単語\t名詞\t手で替えた\n"),
        ),
    ]);
    let before = pc.win_file(ime::DICTIONARY_DB).unwrap();
    let (o, out) = pc.run(DRY);
    assert_eq!(o.kind, Kind::Missing, "{out}");
    assert!(
        out.contains("[dry-run] 公開の辞書の語を 1 語足す: "),
        "{out}"
    );
    assert!(!out.contains("!! 衝突"), "{out}");
    assert_eq!(pc.win_file(ime::DICTIONARY_DB).unwrap(), before);
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(!out.contains("!! 衝突"), "{out}");
    let got = pc.windows_dictionaries();
    assert_eq!(got["手の辞書"], hand);
    assert_eq!(
        got["公開の辞書"],
        format!("{hand}べつのよみ\t別の単語\t名詞\t手で替えた\n{PUBLIC}")
    );
    assert_eq!(pc.kills(), 2);
    // 書く前の Windows 側の辞書は退避してある
    let backups = pc.backups();
    assert!(
        backups.iter().any(|b| pc
            .state()
            .join("backup")
            .join(b)
            .join(ime::DICTIONARY_DB)
            .is_file()),
        "{backups:?}"
    );

    // 読めない Windows 側の辞書には触らない (⚠)
    std::fs::write(pc.ime().join(ime::DICTIONARY_DB), [0xff, 0xff]).unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert!(out.contains("公開の辞書の語は足しません"), "{out}");
    assert_eq!(pc.win_file(ime::DICTIONARY_DB).unwrap(), vec![0xff, 0xff]);

    // 取り込みは辞書を書かない (公開の辞書も)
    pc.put_windows_dictionaries(&[("公開の辞書", hand)]);
    let public_before = std::fs::read(pc.public_dir().join("公開の辞書.tsv")).unwrap();
    let _ = pc.import();
    assert_eq!(
        std::fs::read(pc.public_dir().join("公開の辞書.tsv")).unwrap(),
        public_before
    );
}

/// 足すだけの組み立て: 大文字小文字だけが違う辞書に足し、名前から作る id がほかの辞書と重なればずらす
#[test]
fn add_public_words_matches_names_and_avoids_id_clash() {
    let public =
        ime::dictionaries_from_tsv(&[("Words".to_string(), PUBLIC.to_string())].into()).unwrap();
    let windows =
        ime::dictionaries_from_tsv(&[("words".to_string(), String::new())].into()).unwrap();
    let a = ime::add_public_words(Some(&windows), &public).unwrap();
    assert_eq!((a.words, a.created.len()), (1, 0));
    assert_eq!(
        ime::dictionaries_to_tsv(&a.storage).unwrap()["words"],
        PUBLIC
    );
    // 名前から作る id を、別の名前の辞書がもう使っている
    let mut windows = pb::Message::new(&pb::STORAGE);
    let mut d = pb::Message::new(&pb::USER_DICTIONARY);
    d.set("id", pb::Value::U64(ime::dictionary_id("Words")));
    d.set("name", pb::Value::Bytes(b"other".to_vec()));
    windows.push("dictionaries", pb::Value::Msg(d));
    let a = ime::add_public_words(Some(&windows), &public).unwrap();
    assert_eq!(a.created, vec!["Words"]);
    let ids: Vec<&pb::Value> = a
        .storage
        .values("dictionaries")
        .iter()
        .map(|d| match d {
            pb::Value::Msg(m) => m.get("id").unwrap(),
            _ => unreachable!(),
        })
        .collect();
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn keeps_the_newest_ten_backups() {
    let pc = Pc::new(true);
    pc.run(APPLY);
    for i in 1..=11 {
        std::fs::create_dir_all(
            pc.state()
                .join("backup")
                .join(format!("20000101T0000{i:02}Z-1")),
        )
        .unwrap();
    }
    pc.write_config(TXTPB, KEYMAP2);
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    let b = pc.backups();
    assert_eq!(b.len(), 10);
    assert_eq!(b[0], "20000101T000003Z-1");
}

#[test]
fn kill_results_and_restart_pending() {
    // 動いていない (128) のは成功
    let pc = Pc::new(true);
    pc.fake.lock().unwrap().taskkill_rc = 128;
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("動いていませんでした") && !pc.pending());

    // 落とせない: 印を残して failed。次の回は 2 つとも同じでも落とし直して印を消し、その次は落とさない
    let pc = Pc::new(true);
    pc.fake.lock().unwrap().taskkill_rc = 1;
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("タスクマネージャー") && out.contains("次の apply でも落とし直します"));
    assert!(pc.pending() && pc.kills() == 1);

    // 印がある回の check・dry-run・tasklist が使えない回・取り込みは、印を残して落とさない
    let (o, out) = pc.run(CHECK);
    assert_eq!(o.kind, Kind::Fix, "{out}");
    assert!(out.contains("前回は変換サーバーを落とせていません"));
    let (o, out) = pc.run(DRY);
    assert_eq!(o.kind, Kind::Fix, "{out}");
    assert!(out.contains("[dry-run] 変換サーバーを落とし直します (前回落とせなかった)"));
    pc.fake.lock().unwrap().tasklist_rc = 126;
    let (o, _) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    pc.fake.lock().unwrap().tasklist_rc = 0;
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(pc.pending() && pc.kills() == 1);

    // 印がある回の衝突には、古い設定の書き戻しかもしれないと添える
    pc.put_windows_config(KEYMAP_GUI);
    let (o, out) = pc.run(DRY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert!(out.contains("古い設定が書き戻されたものかもしれません"));
    pc.write_config(TXTPB, KEYMAP_GUI);

    pc.fake.lock().unwrap().taskkill_rc = 0;
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("前回は変換サーバーを落とせなかったので、落とし直します。"));
    assert_eq!(out.matches("同じです: ").count(), 2);
    assert!(!pc.pending() && pc.kills() == 2);
    pc.run(APPLY);
    assert_eq!(pc.kills(), 2);
}

#[test]
fn check_and_dry_run_write_nothing() {
    let pc = Pc::new(true);
    let (o, out) = pc.run(CHECK);
    assert_eq!(o.kind, Kind::Missing, "{out}");
    assert!(out.contains("apply で置く: "));
    let (o, out) = pc.run(DRY);
    assert_eq!(o.kind, Kind::Missing, "{out}");
    assert!(out.contains("[dry-run] 置く: ") && o.text.starts_with("[dry-run] "));
    assert!(pc.fake.lock().unwrap().calls.is_empty());
    assert!(!pc.state().exists() && pc.win_file(ime::CONFIG_DB).is_none());
    pc.run(APPLY);
    pc.write_config(TXTPB, KEYMAP2);
    let (o, out) = pc.run(CHECK);
    assert_eq!(o.kind, Kind::Fix, "{out}");
    assert!(out.contains("apply で上書き (repo 側が進んだ): "));
    let (o, _) = pc.run(Mode::DryRun { force: true });
    assert_eq!(o.kind, Kind::Fix);
    assert_eq!(pc.kills(), 1);
}

#[test]
fn dictionary_conflicts_show_counts_but_no_words() {
    let pc = Pc::new(true);
    let secret = "ひみつのよみ\t秘密の単語\t名詞\t\n";
    let one = "いちのよみ\t一の単語\t名詞\t\n";
    let two = "にのよみ\t二の単語\t名詞\t\n";
    let out_only = "そとのよみ\t外の単語\t名詞\t\nそとのよみに\t外の単語に\t名詞\t\n";
    let in_only = "うちのよみ\t内の単語\t名詞\t\n";
    pc.write_dict("手元の辞書", in_only);
    pc.write_dict("並びの辞書", &format!("{one}{two}"));
    pc.put_windows_config(KEYMAP);
    pc.put_windows_dictionaries(&[
        ("テスト辞書", &format!("{DICT}{secret}")),
        ("並びの辞書", &format!("{two}{one}")),
        ("窓の辞書", out_only),
    ]);
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    let report = format!("{out}\n{}\n{}", o.text, o.notes.join("\n"));
    for w in [
        "てすと",
        "ひみつのよみ",
        "秘密の単語",
        "いちのよみ",
        "一の単語",
        "にのよみ",
        "二の単語",
        "そとのよみ",
        "外の単語",
        "うちのよみ",
        "内の単語",
    ] {
        assert!(
            !report.contains(w),
            "語が出た ({w} の位置: {:?})",
            report.find(w)
        );
    }
    for line in [
        "辞書「テスト辞書」: Windows 側にだけある行 1・repo 側にだけある行 0",
        "辞書「並びの辞書」: 行は同じで、並びだけが違う",
        "辞書「手元の辞書」: repo 側にだけある (1 語)",
        "辞書「窓の辞書」: Windows 側にだけある (2 語)",
        "dotfiles check --steps google-ime --show-words",
    ] {
        assert!(report.contains(line), "{line} が無い");
    }
    // --show-words なら diff を出す (偽の git なので、diff を打ったことだけを見る)
    let (o, out) = pc.run_words(DRY, true);
    assert_eq!(o.kind, Kind::Manual);
    assert!(!out.contains("辞書「") && out.contains("--- Windows 側/x"));
}

#[test]
fn tsv_invisible_differences_and_blank_entries() {
    // 辞書の TSV に出ない項目 (UserDictionaryStorage の version) だけが違う
    let pc = Pc::new(true);
    pc.put_windows_config(KEYMAP);
    let mut s =
        ime::dictionaries_from_tsv(&[("テスト辞書".to_string(), DICT.to_string())].into()).unwrap();
    s.set("version", pb::Value::I32(1));
    std::fs::write(pc.ime().join(ime::DICTIONARY_DB), s.encode()).unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert!(!out.contains("辞書「") && out.contains("どの辞書も TSV に出る中身は同じです"));

    // 読みも単語も空の語だけが違う: 同じ扱いで触らず、落とさない
    let pc = Pc::new(true);
    pc.put_windows_config(KEYMAP);
    let mut s =
        ime::dictionaries_from_tsv(&[("テスト辞書".to_string(), DICT.to_string())].into()).unwrap();
    let mut d = match &s.values("dictionaries")[0] {
        pb::Value::Msg(d) => d.clone(),
        _ => unreachable!(),
    };
    d.set("id", pb::Value::U64(11_262_860_659_733_797_146));
    let mut blank = pb::Message::new(&pb::ENTRY);
    blank.set("pos", pb::Value::I32(1));
    d.push("entries", pb::Value::Msg(blank));
    s.clear("dictionaries");
    s.push("dictionaries", pb::Value::Msg(d));
    std::fs::write(pc.ime().join(ime::DICTIONARY_DB), s.encode()).unwrap();
    let before = pc.win_file(ime::DICTIONARY_DB).unwrap();
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(out.matches("同じです: ").count(), 2);
    assert_eq!(pc.win_file(ime::DICTIONARY_DB).unwrap(), before);
    assert_eq!(pc.kills(), 0);
}

#[test]
fn import_writes_texts_and_records_and_prompts_only_for_changed_repos() {
    let pc = Pc::new(true);
    pc.run(APPLY);
    pc.put_windows_config(KEYMAP_GUI);
    // テキストが変わった repo を git が返す (取り込む前は変更なし)
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(
        std::fs::read_to_string(pc.config_dir().join("keymap.tsv")).unwrap(),
        KEYMAP_GUI
    );
    assert!(
        out.contains("取り込んでもテキストは変わらなかった"),
        "偽の git は変更なしを返す: {out}"
    );
    // 記録は Windows 側の digest: 次の apply は同じ
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(out.matches("同じです: ").count(), 2);

    // テキストが変わった repo でだけ commit を促す (取り込みの前の確かめ (2 回) は変更なし、取り込みの後に変更があると git が返す)
    for (conf, dict) in [(true, false), (false, true), (true, true)] {
        let pc = Pc::new(true);
        pc.run(APPLY);
        let mut dirty = Vec::new();
        if conf {
            dirty.push((
                pc.config_dir(),
                vec![" M keymap.tsv".to_string()],
                Vec::new(),
            ));
        }
        if dict {
            dirty.push((pc.dict_dir(), vec!["?? x.tsv".to_string()], Vec::new()));
        }
        {
            let mut f = pc.fake.lock().unwrap();
            f.dirty = dirty;
            f.dirty_from = 3;
        }
        let (o, out) = pc.import();
        assert_eq!(o.kind, Kind::Ok, "{out}");
        // dotfiles のテキストは PR の手順 (--into なしは runner の clone に書いたので、戻して worktree へ取り込み直す)
        assert_eq!(
            out.contains("==> 設定を win/google-japanese-input へ取り込みました ("),
            conf,
            "{out}"
        );
        assert_eq!(out.contains("runner の clone に書きました"), conf, "{out}");
        assert_eq!(
            out.contains("\n  dotfiles import google-ime --into '"),
            conf,
            "{out}"
        );
        assert_eq!(
            o.notes
                .iter()
                .any(|n| n.contains("worktree を切って --into で取り込み直す")),
            conf,
            "{:?}",
            o.notes
        );
        // dotfiles-private の辞書は今までどおり clone で commit する
        assert_eq!(out.contains("==> 辞書を dotfiles-private ("), dict, "{out}");
        assert_eq!(
            o.notes
                .iter()
                .any(|n| n.contains("dotfiles-private の git diff を見て commit して push する")),
            dict,
            "{:?}",
            o.notes
        );
        assert!(!out.contains("commit するものはありません"), "{out}");
    }
}

/// git が stderr に warning を出しても、変更の行とは数えない (取り込みは止まらず、commit も促さない)
#[test]
fn git_warnings_are_not_changes() {
    let pc = Pc::new(true);
    pc.run(APPLY);
    pc.fake.lock().unwrap().git_warnings =
        vec!["warning: unable to access '/x/.config/git/attributes'".to_string()];
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(out.contains("commit するものはありません"), "{out}");
}

/// taskkill が UTF-8 でない文字コード (日本語の Windows の CP932) で書いた行は、化けたまま出さない
#[test]
fn garbled_taskkill_output_is_not_shown() {
    let pc = Pc::new(true);
    {
        let mut f = pc.fake.lock().unwrap();
        f.taskkill_rc = 1;
        f.taskkill_out = vec![
            "\u{fffd}\u{fffd}: \u{fffd}\u{fffd}".to_string(),
            "ERROR: access denied".to_string(),
        ];
    }
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(!out.contains('\u{fffd}') && out.contains("ERROR: access denied"));
    assert!(
        out.contains("UTF-8 で読めない行は出していない") && out.contains("taskkill の終了コード 1")
    );
}

/// --into: 設定のテキストはその checkout にだけ書き (辞書は runner の clone の隣の dotfiles-private)、commit していない変更もそこで確かめ、案内は
/// その checkout での commit・push・PR。dotfiles の checkout でない (config.txtpb が無い) ときは git も打たずに止まる
#[test]
fn import_into_writes_config_only_into_the_given_checkout() {
    let pc = Pc::new(true);
    pc.run(APPLY);
    pc.put_windows_config(KEYMAP_GUI);
    let wt = pc.root().join("wt");
    let wt_conf = join_segments(&wt, CONFIG_REL);
    std::fs::create_dir_all(&wt_conf).unwrap();
    std::fs::write(wt_conf.join("config.txtpb"), TXTPB).unwrap();
    std::fs::write(wt_conf.join("keymap.tsv"), KEYMAP).unwrap();
    {
        // 取り込みの前の確かめ (2 回) は変更なし、取り込みの後に worktree のテキストが変わったと git が返す
        let mut f = pc.fake.lock().unwrap();
        f.dirty = vec![(
            wt_conf.clone(),
            vec![" M keymap.tsv".to_string()],
            Vec::new(),
        )];
        f.dirty_from = 3;
    }
    let (o, out) = pc.ctx_run(|ctx| import(ctx, Some(&wt)));
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(
        std::fs::read_to_string(wt_conf.join("keymap.tsv")).unwrap(),
        KEYMAP_GUI
    );
    // runner の clone のテキストは書かない
    assert_eq!(
        std::fs::read_to_string(pc.config_dir().join("keymap.tsv")).unwrap(),
        KEYMAP
    );
    assert!(pc.fake.lock().unwrap().git_dirs.contains(&wt_conf), "{out}");
    assert!(
        !pc.fake.lock().unwrap().git_dirs.contains(&pc.config_dir()),
        "{out}"
    );
    let w = wt.display().to_string();
    let keymap = format!("{CONFIG_REL}/keymap.tsv");
    for want in [
        format!("git -C '{w}' commit -m '{}'", PR.commit_message),
        format!("git -C '{w}' push -u origin HEAD"),
        format!(
            "git -C '{}' worktree remove '{w}'",
            pc.root().join("repo").display()
        ),
    ] {
        assert!(out.contains(&want), "{want}\n{out}");
    }
    // diff と add -A には、取り込みが書いたテキストを並べる
    for head in [
        format!("git -C '{w}' diff -- "),
        format!("git -C '{w}' add -A -- "),
    ] {
        assert!(
            out.lines()
                .any(|l| l.trim_start().starts_with(&head) && l.contains(&keymap)),
            "{head}\n{out}"
        );
    }
    assert!(!out.contains("runner の clone に書きました"), "{out}");

    // dotfiles の checkout でない: 何も書かず、git も打たない
    let empty = pc.root().join("not-a-checkout");
    std::fs::create_dir_all(&empty).unwrap();
    pc.fake.lock().unwrap().git_dirs.clear();
    let record = std::fs::read(pc.record()).unwrap();
    let (o, out) = pc.ctx_run(|ctx| import(ctx, Some(&empty)));
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("dotfiles の checkout ではないか"), "{out}");
    assert!(pc.fake.lock().unwrap().git_dirs.is_empty(), "{out}");
    assert!(!join_segments(&empty, CONFIG_REL).exists());
    assert_eq!(std::fs::read(pc.record()).unwrap(), record);
}

/// 取り込みが設定のテキストに書く・消すものを、checkout からの相対で数える (無かったファイルは新しくできる側。辞書のディレクトリは数えない)
#[test]
fn config_written_counts_only_config_texts() {
    let pc = Pc::new(true);
    let conf = pc.config_dir();
    let ops = vec![
        ime::FileOp::Write(conf.join("keymap.tsv"), String::new()),
        ime::FileOp::Write(conf.join("romaji.tsv"), String::new()),
        ime::FileOp::Remove(conf.join("config.txtpb")),
        ime::FileOp::Write(pc.dict_dir().join("x.tsv"), String::new()),
    ];
    let w = config_written(&conf, &ops);
    assert_eq!(
        w.paths,
        vec![
            format!("{CONFIG_REL}/keymap.tsv"),
            format!("{CONFIG_REL}/romaji.tsv"),
            format!("{CONFIG_REL}/config.txtpb"),
        ]
    );
    assert_eq!(w.added, vec![format!("{CONFIG_REL}/romaji.tsv")]);
}

/// PR の目印は config.txtpb (CONFIG_REL と ime::TXTPB をつないだもの)
#[test]
fn pr_marker_is_the_config_text() {
    assert_eq!(PR.marker, format!("{CONFIG_REL}/{}", ime::TXTPB));
}

#[test]
fn import_refuses_uncommitted_changes_and_unknown_checkouts() {
    let pc = Pc::new(true);
    pc.run(APPLY);
    let record = std::fs::read(pc.record()).unwrap();
    pc.put_windows_config(KEYMAP_GUI);
    pc.fake.lock().unwrap().dirty = vec![(
        pc.config_dir(),
        vec![" M win/google-japanese-input/keymap.tsv".to_string()],
        vec![" M keymap.tsv".to_string()],
    )];
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(
        out.contains("google-japanese-input に commit していない変更があります")
            && out.contains("M keymap.tsv")
    );
    assert_eq!(
        std::fs::read_to_string(pc.config_dir().join("keymap.tsv")).unwrap(),
        KEYMAP
    );
    assert_eq!(std::fs::read(pc.record()).unwrap(), record);
    // dotfiles-private の側
    pc.fake.lock().unwrap().dirty = vec![(
        pc.dict_dir(),
        vec!["?? 新しい辞書.tsv".to_string()],
        vec!["?? 新しい辞書.tsv".to_string()],
    )];
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("dictionaries に commit していない変更があります"));
    // git の checkout か確かめられない
    pc.fake.lock().unwrap().dirty.clear();
    pc.fake.lock().unwrap().git_fails = true;
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Failed, "{out}");
    assert!(out.contains("確かめられません"));
    assert_eq!(
        std::fs::read_to_string(pc.config_dir().join("keymap.tsv")).unwrap(),
        KEYMAP
    );
}

#[test]
fn word_registered_dictionary_conflicts_then_imports_cleanly() {
    let pc = Pc::new(true);
    pc.put_windows_config(KEYMAP);
    // 単語登録の形 (comment の無い語) と、表で編集した語 (空のコメントがある)
    let mut d = pb::Message::new(&pb::USER_DICTIONARY);
    d.set("id", pb::Value::U64(11_262_860_659_733_797_146));
    d.set("name", pb::Value::Bytes("テスト辞書".as_bytes().to_vec()));
    for (k, v, comment) in [
        ("てすと", "テスト", Some("")),
        ("かくうのよみ", "架空の単語", None),
    ] {
        let mut e = pb::Message::new(&pb::ENTRY);
        e.set("key", pb::Value::Bytes(k.as_bytes().to_vec()));
        e.set("value", pb::Value::Bytes(v.as_bytes().to_vec()));
        if let Some(c) = comment {
            e.set("comment", pb::Value::Bytes(c.as_bytes().to_vec()));
        }
        e.set("pos", pb::Value::I32(1));
        d.push("entries", pb::Value::Msg(e));
    }
    let mut s = pb::Message::new(&pb::STORAGE);
    s.push("dictionaries", pb::Value::Msg(d));
    std::fs::write(pc.ime().join(ime::DICTIONARY_DB), s.encode()).unwrap();
    let (o, _) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Manual);
    let (o, out) = pc.import();
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(
        std::fs::read_to_string(pc.dict_dir().join("テスト辞書.tsv")).unwrap(),
        "てすと\tテスト\t名詞\t\nかくうのよみ\t架空の単語\t名詞\t\n"
    );
    let (o, out) = pc.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert_eq!(out.matches("同じです: ").count(), 2);
    assert_eq!(pc.kills(), 0);
}

#[test]
fn check_without_records_explains_and_points_to_the_fixes() {
    let mut pc = Pc::new(true);
    pc.host = RUNNER_HOST;
    pc.run(APPLY);
    std::fs::remove_file(pc.record()).unwrap();
    let (o, out) = pc.run(CHECK);
    assert_eq!(o.kind, Kind::Ok, "{out}");
    assert!(
        out.contains("置いた記録がまだ無いファイルが 2 件あります"),
        "{out}"
    );
    pc.put_windows_config(KEYMAP_GUI);
    let (o, out) = pc.run(CHECK);
    assert_eq!(o.kind, Kind::Manual, "{out}");
    assert!(
        out.contains(
            "   Windows 側の値を repo へ取り込むなら、worktree を切って --into で取り込み、PR にします"
        ) && out.contains("google-ime-settings' -b chore/google-ime-settings origin/main")
            && out.contains("     dotfiles import google-ime --into '"),
        "{out}"
    );
    assert!(
        o.notes.iter().any(|n| n.contains(
            "衝突は上の出力の解き方で直す (Windows 側の中身をテキストへ取り込む (worktree を切って dotfiles import google-ime --into '<worktree>' で取り込み、PR にする (手順は上の出力)) か、dotfiles apply --steps google-ime --force)"
        )),
        "{:?}",
        o.notes
    );
}

/// 記録と印と退避の名前・待つ秒数・置き先 (前に WSL の script が使っていた名前のまま)
#[test]
fn texts_and_names() {
    assert_eq!(
        (
            RECORD_FILE,
            PENDING_FILE,
            STATE_REL,
            KEEP_BACKUPS,
            TASK_SECS
        ),
        (
            "deployed.json",
            "restart-pending",
            "google-japanese-input",
            10,
            30
        )
    );
    assert_eq!(WATCHED, ["config.txtpb", "keymap.tsv", "romaji.tsv"]);
    // 辞書を扱うホストの取り込みは、dotfiles の公開の辞書も確かめる
    assert_eq!(watched(false), WATCHED);
    assert_eq!(
        watched(true),
        ["config.txtpb", "keymap.tsv", "romaji.tsv", "dictionaries"]
    );
    assert_eq!(PUBLIC_DICT_SUB, "dictionaries");
    assert_eq!(CONFIG_REL, "win/google-japanese-input");
    assert_eq!(DICT_REL, "google-japanese-input/dictionaries");
    assert_eq!(IME_REL, "AppData/LocalLow/Google/Google Japanese Input");
    // config.txtpb の頭は google_ime.py と同じ字
    let py = std::fs::read_to_string(crate::hooks::parity::repo_file(
        "nix/pkgs/pjp-google-ime/google_ime.py",
    ))
    .unwrap()
    .replace("\r\n", "\n");
    for line in ime::TXTPB_HEADER.lines() {
        assert!(
            py.contains(&format!("\"{line}\\n\"")),
            "google_ime.py に {line} が無い"
        );
    }
}

// ------------------------------------------------------------------ pjp-google-ime (Python の版) との突き合わせ

#[cfg(unix)]
mod parity {
    use super::super::*;
    use super::{DICT, KEYMAP, KEYMAP_GUI, KEYMAP2, TXTPB};
    use crate::hooks::parity as bash;
    use crate::testutil::TempDir;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::OnceLock;

    /// pjp-google-ime の exe。`PJP_GOOGLE_IME` があればそれ、無ければ repo の flake から nix で作る (nix が無ければ飛ばす。
    /// `DOTFILES_WIN_NIX_PARITY=1` なら飛ばさずに落ちる。CI の Linux の job)
    fn tool() -> Option<PathBuf> {
        static TOOL: OnceLock<Option<PathBuf>> = OnceLock::new();
        TOOL.get_or_init(|| {
            let must = std::env::var("DOTFILES_WIN_NIX_PARITY").is_ok_and(|v| v == "1");
            if let Some(p) = std::env::var_os("PJP_GOOGLE_IME") {
                return Some(PathBuf::from(p));
            }
            let flake = std::fs::canonicalize(bash::repo_file("nix")).unwrap();
            let out = Command::new("nix")
                .arg("build")
                .arg("--no-link")
                .arg("--print-out-paths")
                .arg(format!("path:{}#pjp-google-ime", flake.display()))
                .stdin(std::process::Stdio::null())
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    let p = String::from_utf8(o.stdout).unwrap();
                    Some(PathBuf::from(p.trim()).join("bin").join("pjp-google-ime"))
                }
                other => {
                    assert!(
                        !must,
                        "DOTFILES_WIN_NIX_PARITY=1 なのに pjp-google-ime を作れない: {other:?}"
                    );
                    None
                }
            }
        })
        .clone()
    }

    /// pjp-google-ime を流す (終了コードと stdout)
    fn py(args: &[&str]) -> (i32, String) {
        let o = Command::new(tool().unwrap())
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    }

    fn write_texts(dir: &Path, files: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        for (n, t) in files {
            std::fs::write(dir.join(n), t).unwrap();
        }
    }

    /// 設定のテキストの組 (名前と、config_dir に置くファイル)。作り物で、repo のものも入れる
    fn config_cases() -> Vec<(String, Vec<(String, String)>)> {
        let repo = bash::repo_file("win/google-japanese-input");
        let read = |n: &str| std::fs::read_to_string(repo.join(n)).unwrap();
        let mut c: Vec<(String, Vec<(String, String)>)> = Vec::new();
        let mut add = |name: &str, files: &[(&str, &str)]| {
            c.push((
                name.to_string(),
                files
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect(),
            ))
        };
        add(
            "repo",
            &[
                ("config.txtpb", &read("config.txtpb")),
                ("keymap.tsv", &read("keymap.tsv")),
            ],
        );
        add("min", &[("config.txtpb", TXTPB), ("keymap.tsv", KEYMAP)]);
        add(
            "crlf",
            &[
                ("config.txtpb", &TXTPB.replace('\n', "\r\n")),
                ("keymap.tsv", &KEYMAP2.replace('\n', "\r\n")),
            ],
        );
        add(
            "romaji",
            &[
                ("config.txtpb", TXTPB),
                ("keymap.tsv", KEYMAP),
                ("romaji.tsv", "a\tあ\nka\tか\nnn\tん\tn\nx\t\ty\n"),
            ],
        );
        add(
            "no-keymap",
            &[("config.txtpb", "session_keymap: MSIME\nverbose_level: 1\n")],
        );
        add(
            "every-kind",
            &[(
                "config.txtpb",
                "# コメント\nverbose_level: -3\nsession_keymap: NONE\noverlay_keymaps: [ATOK, OVERLAY_FOR_TEST]\noverlay_keymaps: 2\n\
                     character_form_rules < group: 'x\\'y' preedit_character_form: HALF_WIDTH >\ncharacter_form_rules { group: \"\\u3042\\x41\\101\" \"\\\"\\\\\" }\n\
                     character_form_rules { group: \"\\t\\001\\177é😀\" conversion_character_form: 3 }\n\
                     information_list_config: { }\nauto_conversion_key: 0x0f, suggestions_size: 010; composing_timeout_threshold_msec: -2147483648\n\
                     incognito_mode: t use_mode_indicator: False\n",
            )],
        );
        add(
            "custom-without-keymap",
            &[("config.txtpb", "session_keymap: CUSTOM\n")],
        );
        add(
            "bad-enum",
            &[
                ("config.txtpb", "session_keymap: 6\n"),
                ("keymap.tsv", KEYMAP),
            ],
        );
        add(
            "bad-field",
            &[("config.txtpb", "nosuch: 1\n"), ("keymap.tsv", KEYMAP)],
        );
        add(
            "general-config",
            &[
                ("config.txtpb", "general_config { config_version: 1 }\n"),
                ("keymap.tsv", KEYMAP),
            ],
        );
        add(
            "table-in-txtpb",
            &[
                ("config.txtpb", "custom_roman_table: \"a\"\n"),
                ("keymap.tsv", KEYMAP),
            ],
        );
        add(
            "dup",
            &[("config.txtpb", "verbose_level: 1\nverbose_level: 1\n")],
        );
        add(
            "bad-keymap-state",
            &[
                ("config.txtpb", TXTPB),
                (
                    "keymap.tsv",
                    "status\tkey\tcommand\nDirect input\tF13\tIMEOn\n",
                ),
            ],
        );
        add(
            "bad-keymap-header",
            &[
                ("config.txtpb", TXTPB),
                ("keymap.tsv", "DirectInput\tF13\tIMEOn\n"),
            ],
        );
        add(
            "empty-keymap",
            &[
                ("config.txtpb", TXTPB),
                ("keymap.tsv", "status\tkey\tcommand\n"),
            ],
        );
        add(
            "bad-romaji",
            &[
                ("config.txtpb", TXTPB),
                ("keymap.tsv", KEYMAP),
                ("romaji.tsv", "a\n"),
            ],
        );
        add("bom", &[("config.txtpb", "\u{feff}verbose_level: 1\n")]);
        add(
            "bad-escape",
            &[(
                "config.txtpb",
                "character_form_rules { group: \"\\xe3\\x81\" }\n",
            )],
        );
        add(
            "unicode-space",
            &[("config.txtpb", "verbose_level:\u{3000}1\r\n")],
        );
        add(
            "lone-cr",
            &[
                ("config.txtpb", TXTPB),
                ("keymap.tsv", &KEYMAP.replace('\n', "\r")),
            ],
        );
        c
    }

    /// 辞書の組 (名前と、{辞書の名前: TSV})。語は作り物
    fn dictionary_cases() -> Vec<(String, Vec<(String, String)>)> {
        let mut c: Vec<(String, Vec<(String, String)>)> = Vec::new();
        let mut add = |name: &str, files: &[(&str, &str)]| {
            c.push((
                name.to_string(),
                files
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect(),
            ))
        };
        add("one", &[("テスト辞書", DICT)]);
        add("none", &[]);
        add("empty", &[("空の辞書", "")]);
        add(
            "many",
            &[
                ("b", "よみ\tたんご\t名詞\tこめんと\nあ\tア\t固有名詞\n"),
                ("a", "かお\t(^_^)\t顔文字\t\r\nき\t記\t記号\n"),
                ("名前に 空白", "x\ty\t抑制単語\tz\n"),
                ("😀", "え\t絵\t品詞なし\t\n"),
            ],
        );
        add("three-columns", &[("d", "あ\tア\t名詞\n")]);
        add("lone-cr", &[("d", "あ\tア\t名詞\t\rい\tイ\t名詞\t\r")]);
        add("bad-columns", &[("d", "あ\tア\n")]);
        add("bad-pos", &[("d", "あ\tア\t名詞もどき\n")]);
        add("empty-reading", &[("d", "\tア\t名詞\n")]);
        add("hidden-name", &[(".d", "あ\tア\t名詞\n")]);
        add("blank-line", &[("d", "あ\tア\t名詞\n\n")]);
        c
    }

    /// 組み立てたバイト列が pjp-google-ime build と同じ。読めないテキストは両方が止める
    #[test]
    fn builds_like_pjp_google_ime() {
        if tool().is_none() {
            return;
        }
        let t = TempDir::new("ime-parity-build");
        for (i, (name, files)) in config_cases().into_iter().enumerate() {
            let dir = t.path().join(format!("c{i}"));
            let files: Vec<(&str, &str)> = files
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            write_texts(&dir.join("conf"), &files);
            let out = dir.join("out");
            let (rc, _) = py(&[
                "build",
                "--config-dir",
                dir.join("conf").to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ]);
            let ours = ime::build(&dir.join("conf"), None);
            match ours {
                Ok(b) => {
                    assert_eq!(rc, 0, "{name}: pjp-google-ime は止めた");
                    assert_eq!(
                        std::fs::read(out.join("config1.db")).unwrap(),
                        b.config,
                        "{name}"
                    );
                }
                Err(e) => assert_ne!(rc, 0, "{name}: runner だけが止めた ({e})"),
            }
        }
        for (i, (name, dicts)) in dictionary_cases().into_iter().enumerate() {
            let dir = t.path().join(format!("d{i}"));
            write_texts(
                &dir.join("conf"),
                &[("config.txtpb", TXTPB), ("keymap.tsv", KEYMAP)],
            );
            std::fs::create_dir_all(dir.join("dict")).unwrap();
            for (n, text) in &dicts {
                std::fs::write(dir.join("dict").join(format!("{n}.tsv")), text).unwrap();
            }
            let out = dir.join("out");
            let (rc, _) = py(&[
                "build",
                "--config-dir",
                dir.join("conf").to_str().unwrap(),
                "--dictionary-dir",
                dir.join("dict").to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ]);
            match ime::build(&dir.join("conf"), Some(&dir.join("dict"))) {
                Ok(b) => {
                    assert_eq!(rc, 0, "{name}: pjp-google-ime は止めた");
                    assert_eq!(
                        std::fs::read(out.join("config1.db")).unwrap(),
                        b.config,
                        "{name}"
                    );
                    assert_eq!(
                        std::fs::read(out.join("user_dictionary.db")).unwrap(),
                        b.dictionary.unwrap(),
                        "{name}"
                    );
                }
                Err(e) => assert_ne!(rc, 0, "{name}: runner だけが止めた ({e})"),
            }
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// 作ったバイナリ (画面で作った形・知らない項目・壊れたものなど) の digest とテキストへ戻したものが、pjp-google-ime digest・decode と同じ
    #[test]
    fn digests_and_decodes_like_pjp_google_ime() {
        if tool().is_none() {
            return;
        }
        let base_cfg = ime::config_from_text(TXTPB, Some(KEYMAP), None)
            .unwrap()
            .encode();
        let gui_cfg = ime::config_from_text(TXTPB, Some(KEYMAP_GUI), None)
            .unwrap()
            .encode();
        let configs: Vec<(&str, Vec<u8>)> = vec![
            ("base", base_cfg.clone()),
            ("gui", gui_cfg),
            // general_config { config_version: 1 last_modified_product_version: "2.29" } を後ろに足した
            (
                "general-config",
                [base_cfg.clone(), hex("0a0808011204322e3239")].concat(),
            ),
            ("unknown-field", [base_cfg, hex("f80701")].concat()),
            ("unknown-enum", hex("c80206")),
            ("empty-tables", hex("5000d20200da0200")),
            ("no-verbose", hex("c80202")),
            ("bad-utf8-group", hex("b203040a02e381")),
            ("bad-utf8-table", hex("d20201ff")),
            ("broken", vec![0xff, 0xff, 0xff]),
            ("empty", Vec::new()),
            ("negative", hex("50feffffff0f")),
            ("packed-unknown", hex("a204020107")),
            ("packed-truncated", hex("a204020180")),
        ];
        let d = |pairs: &[(&str, &str)]| {
            ime::dictionaries_from_tsv(
                &pairs
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect(),
            )
            .unwrap()
            .encode()
        };
        let entry = |fields: &[(&str, &[u8])], pos: Option<i32>| {
            let mut e = pb::Message::new(&pb::ENTRY);
            for (k, v) in fields {
                e.set(k, pb::Value::Bytes(v.to_vec()));
            }
            if let Some(p) = pos {
                e.set("pos", pb::Value::I32(p));
            }
            pb::Value::Msg(e)
        };
        let storage = |name: Option<&[u8]>, id: Option<u64>, entries: Vec<pb::Value>| {
            let mut dict = pb::Message::new(&pb::USER_DICTIONARY);
            if let Some(i) = id {
                dict.set("id", pb::Value::U64(i));
            }
            if let Some(n) = name {
                dict.set("name", pb::Value::Bytes(n.to_vec()));
            }
            for e in entries {
                dict.push("entries", e);
            }
            let mut s = pb::Message::new(&pb::STORAGE);
            s.push("dictionaries", pb::Value::Msg(dict));
            s.encode()
        };
        let dicts: Vec<(&str, Vec<u8>)> = vec![
            ("one", d(&[("テスト辞書", DICT)])),
            ("two", d(&[("b", "い\tイ\t名詞\tc\n"), ("a", DICT)])),
            // 単語登録の形 (comment の無い語)・空の語・乱数の id
            (
                "wordreg",
                storage(
                    Some("テスト辞書".as_bytes()),
                    Some(11_262_860_659_733_797_146),
                    vec![
                        entry(
                            &[
                                ("key", "かくうのよみ".as_bytes()),
                                ("value", "架空の単語".as_bytes()),
                            ],
                            Some(1),
                        ),
                        entry(&[], Some(1)),
                    ],
                ),
            ),
            (
                "locale",
                storage(
                    Some(b"d"),
                    None,
                    vec![entry(
                        &[("key", b"a"), ("value", b"b"), ("locale", b"ja")],
                        None,
                    )],
                ),
            ),
            (
                "no-pos",
                storage(
                    Some(b"d"),
                    None,
                    vec![entry(&[("key", b"a"), ("value", b"b")], None)],
                ),
            ),
            (
                "tab",
                storage(
                    Some(b"d"),
                    None,
                    vec![entry(&[("key", b"a\tb"), ("value", b"c")], Some(1))],
                ),
            ),
            (
                "bad-utf8-word",
                storage(
                    Some(b"d"),
                    None,
                    vec![entry(&[("key", b"\xff"), ("value", b"c")], Some(1))],
                ),
            ),
            (
                "dup-names",
                [
                    storage(Some(b"d"), None, vec![]),
                    storage(Some(b"d"), None, vec![]),
                ]
                .concat(),
            ),
            ("unknown-pos", hex("12071a016422022863")),
            ("blank", hex("12071a016422020a00")),
            ("no-name", hex("120822060a0161120162")),
            ("broken", vec![0x12, 0x05]),
            ("version", hex("0801")),
            ("bad-utf8-name", hex("12031a01ff")),
            ("mixed-names", hex("12031a016112031a01ff")),
        ];

        let t = TempDir::new("ime-parity-digest");
        for (kind, cases) in [(Db::Config, &configs), (Db::Dictionary, &dicts)] {
            let k = if kind == Db::Config {
                "config"
            } else {
                "dictionary"
            };
            for (name, bytes) in cases {
                let file = t.path().join(format!("{k}-{name}.db"));
                std::fs::write(&file, bytes).unwrap();
                let (rc, out) = py(&["digest", "--kind", k, file.to_str().unwrap()]);
                match ime::digest(kind, bytes, "x") {
                    Ok(dg) => assert_eq!((rc, out.trim()), (0, dg.as_str()), "{k} {name}"),
                    Err(e) => {
                        assert_ne!(rc, 0, "{k} {name}: runner だけが digest を出せない ({e})")
                    }
                }
                let dec = t.path().join(format!("dec-{k}-{name}"));
                let (rc, _) = py(&[
                    "decode",
                    "--kind",
                    k,
                    file.to_str().unwrap(),
                    "--out",
                    dec.to_str().unwrap(),
                ]);
                match ime::decode(kind, bytes, "x") {
                    Ok(ime::Decoded::Config(c)) => {
                        assert_eq!(rc, 0, "{k} {name}: pjp-google-ime は戻せない");
                        let rd = |n: &str| std::fs::read_to_string(dec.join(n)).ok();
                        assert_eq!(
                            rd("config.txtpb").as_deref(),
                            Some(c.txtpb.as_str()),
                            "{k} {name}"
                        );
                        assert_eq!(rd("keymap.tsv"), c.keymap, "{k} {name}");
                        assert_eq!(rd("romaji.tsv"), c.romaji, "{k} {name}");
                    }
                    Ok(ime::Decoded::Dictionaries(m)) => {
                        assert_eq!(rc, 0, "{k} {name}: pjp-google-ime は戻せない");
                        let theirs: BTreeMap<String, String> =
                            ime::tsv_files(&dec.join("dictionaries"))
                                .unwrap()
                                .into_iter()
                                .map(|(n, p)| (n, std::fs::read_to_string(p).unwrap()))
                                .collect();
                        assert_eq!(theirs, m, "{k} {name}");
                    }
                    Err(e) => assert_ne!(rc, 0, "{k} {name}: runner だけが戻せない ({e})"),
                }
            }
        }
    }

    /// 取り込みで書くテキストが pjp-google-ime import と同じ (書いた・消したファイルの行も)
    #[test]
    fn imports_like_pjp_google_ime() {
        if tool().is_none() {
            return;
        }
        let t = TempDir::new("ime-parity-import");
        let cfg = ime::config_from_text(TXTPB, Some(KEYMAP_GUI), Some("a\tあ\n")).unwrap();
        let dicts = ime::dictionaries_from_tsv(
            &[
                ("テスト辞書".to_string(), DICT.to_string()),
                ("新しい辞書".to_string(), "あ\tア\t名詞\tx\n".to_string()),
            ]
            .into(),
        )
        .unwrap();
        for side in ["py", "rn"] {
            let w = t.path().join(side).join("win");
            std::fs::create_dir_all(&w).unwrap();
            std::fs::write(w.join("config1.db"), cfg.encode()).unwrap();
            std::fs::write(w.join("user_dictionary.db"), dicts.encode()).unwrap();
            write_texts(
                &t.path().join(side).join("conf"),
                &[("config.txtpb", TXTPB), ("keymap.tsv", KEYMAP)],
            );
            write_texts(
                &t.path().join(side).join("dict"),
                &[
                    ("テスト辞書.tsv", "古い\t語\t名詞\t\n"),
                    ("消える辞書.tsv", ""),
                ],
            );
        }
        let p = |s: &str, n: &str| t.path().join(s).join(n);
        let (rc, out) = py(&[
            "import",
            "--windows-dir",
            p("py", "win").to_str().unwrap(),
            "--config-dir",
            p("py", "conf").to_str().unwrap(),
            "--dictionary-dir",
            p("py", "dict").to_str().unwrap(),
        ]);
        assert_eq!(rc, 0);
        let r = ime::import(&p("rn", "win"), &p("rn", "conf"), Some(&p("rn", "dict"))).unwrap();
        let ours: Vec<String> = r
            .lines
            .iter()
            .map(|l| l.replace(&format!("{}/rn/", t.path().display()), ""))
            .collect();
        let theirs: Vec<String> = out
            .lines()
            .map(|l| l.replace(&format!("{}/py/", t.path().display()), ""))
            .collect();
        assert_eq!(ours, theirs);
        for dir in ["conf", "dict"] {
            let list = |s: &str| -> Vec<(String, Vec<u8>)> {
                let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(p(s, dir))
                    .unwrap()
                    .map(|e| e.unwrap())
                    .map(|e| {
                        (
                            e.file_name().to_string_lossy().into_owned(),
                            std::fs::read(e.path()).unwrap(),
                        )
                    })
                    .collect();
                v.sort();
                v
            };
            assert_eq!(list("py"), list("rn"), "{dir}");
        }
    }
}
