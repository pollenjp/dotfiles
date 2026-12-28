//! `pjp child` (spec §7.4〜§7.8): ハブの会話が、子のマシンに子の Claude Code を立てる・読む・送る・片付ける。
//!
//! 子のマシンのコマンドは `hc exec [--on <m>]` で打ち、子の claude は `hc run --on <m> --outlive-parent` で立てる
//! (ハブの会話の子になる)。英字の控えはハブのマシンに置く ([`crate::ledger`])。

mod account;
mod agent;
mod cleanup;
mod grand;
mod level;
pub mod login;
mod machine;
mod misc;
mod new;
pub mod rules;
mod sync;

use std::io::Write;

use pjp_core::exit::{self, CONFIG};
use pjp_core::hub_config::HubCli;
use pjp_core::{Error, Result};
use serde_json::Value;

use crate::hc::{Hc, Runner, label_of};
use crate::ledger::{Ledger, Row};

pub use account::Account;
pub use agent::not_typeable;
pub(crate) use level::{Picked, level_flag};
pub use machine::WSL_ADD;
pub(crate) use new::cli_effort;
pub use new::end_terminal;

const USAGE: &str = "\
pjp child — hc と herdr-app で子のエージェント (Claude Code・Antigravity agy・Codex CLI codex) を立てる・読む・送る・片付ける (ハブの会話から打つ)

使い方:
  pjp child new --agent <名前> --label '<repo>: <一言>' --brief <依頼のファイル>
                (--repo <owner/repo> | --checkout <子のマシンの repo> | --dir <子のマシンのディレクトリ>)
                [--on <machine>|local|wsl|auto] [--base <branch>] [--cli claude|agy|codex]
                [--level L1|L2|L3|L4 | [--model <id>] [--effort low|medium|high|xhigh|max (既定 high)]] [--no-effort-cap]
                [--pack <pack>]… [--synced <名前>]… [--account <名前>|default] [--ticket <TKT-n>] [--dry-run]
  pjp child restart <英字> [--cli claude|agy|codex] [--level … | [--model <id>] [--effort …]] [--no-effort-cap] [--pack …]… [--synced …]…
                [--session <会話の ID> | --fresh] [--brief <ファイル>] [--force]
                [--account <名前>|default] [--ticket <TKT-n>]
  pjp child rules [--path] [--init] [--ticket <TKT-n>]
                ハブ PC 上のローカルルール (~/.config/pjp/hub.toml の [child]・[handoff] と ~/.config/pjp/child-rules.md) を確認する・無ければ作る
  pjp child rules sync [--check | --dry-run] [--force | --accept-local] [--source <既定の child-rules.md>]
                dotfiles の既定の child-rules.md を、ローカルの変更を残して配る (dotfiles apply と ~/dotfiles/setup が打つ)
  pjp child ls [--all] [--ticket <TKT-n>]
  pjp child send <英字> (--file <ファイル> | <文>) [--no-agent-check] [--ticket <TKT-n>]
  pjp child read <英字> [--lines N] [--ticket <TKT-n>]
  pjp child report (<文> | --file <ファイル>) [--no-agent-check]   子の会話から、親 (指揮役) に 1 行で知らせる
  pjp child cleanup <英字> [--no-pr] [--branch <作業の branch>] [--repo <owner/repo>] [--force] [--dry-run]
                [--ticket <TKT-n>]
  pjp child env [-u <名前>]… [<名前>=<値>]… -- <コマンド> [<引数>…]
                環境変数を付け外ししてコマンドを起こす (Windows の --on local の子起動用)
  pjp child rm-worktree [--dry-run]
                今の Orca の worktree を確かめてから消す (Orca の端末の中で。Quick Commands から打つ。pjp child rm-worktree --help)

new      子のマシンで checkout を探し (無ければ ghq get)、fetch して既定の branch から worktree/<名前> を切って
         ~/.herdr/worktrees/<repo>/<名前> に worktree を作り、herdr-app の space を作って、hc run で子を立てる。
         --cli を省くと、親の端末が Antigravity で動いているときは agy、Codex で動いているときは codex、それ以外は claude になる。
         --level は、性能レベル (弱い順に L1〜L4。L2 でも 2 でもよい) の対応表の、選ばれた CLI の列から model と effort の両方を引く
         (表は pjp agent level。--model・--effort とは一緒に渡せない)。hub.toml の既定の model・effort より先に効き、max_effort の上限は
         --level にも効く (下がったら、名前に effort を含む agy の model も同じ水準にする)。
         cli=agy のときは agy --dangerously-skip-permissions [--model <id>] --effort <effort> -i <依頼>、cli=codex のときは
         codex --dangerously-bypass-approvals-and-sandbox [--model <id>] -c model_reasoning_effort=\"<effort>\" <依頼> で立て、
         どちらも git の無署名と GitHub HTTPS の GIT_CONFIG_* と、子のマシンの PR の既定の Assignee (PJP_PR_ASSIGNEE か
         ~/.local/state/dotfiles/pr-assignee.json) があれば PJP_PR_ASSIGNEE を env で渡す (--account は断る)。
         --pack は、その話題の skill を子の一覧に出す (claude は --settings、agy は子のマシンの入口の dir を --add-dir で渡す)。--pack は codex で、
         --synced は agy と codex で無視して note を出す。
         依頼は起動の引数で渡す。英字は親のチケットごとに A・B… と振る (使い回さない)。
         herdr-app の無いマシン (Linux のハブ) では、新しい id の label herdr.space・herdr.tab で立てて herdr-app (Windows) に
         space を作らせ、子のマシンの hc の doc herdr-app で名前を付ける (herdr-app が作らなければ、名前つきの space を doc に足す)。
         GitHub へ出る fetch・ghq get は gh の資格情報で打つ (git gh があればそれ、無ければ同じ組を git -c・env で付ける)。
         cli=claude の子はハブと同じ Claude のアカウントで立てる: ハブの CLAUDE_CONFIG_DIR が空・~/.claude なら素の claude、
         ~/.claude-<名前> なら子のマシンの claude-<名前> (--account で替える。default は素の claude)。claude-<名前> が無い・
         用意 (~/.claude-<名前>/.credentials.json か ~/.config/claude-accounts/<名前>.env) が無ければ、何も作らずに止まる。
         ~/.config/pjp/hub.toml の [child] で既定の CLI・effort・上限 max_effort・model・account を制御でき (--no-effort-cap で
         max_effort キャップを外せる)、~/.config/pjp/child-rules.md に有効な本文があれば未確認・更新時に 1 回止めて最新全文を出す
restart  同じ worktree・英字で子を立て直す (claude・agy は --continue / --session なら --resume <ID>、codex は resume --last /
         --session なら resume <ID>)。effort を上げるときなど。
         --fresh は前の会話を続けずに新しい会話で立てる (前の作業の文脈を持ち越さない。--brief が要り、pjp.ticket は引き継がない)
         cli・effort・model・pack・アカウントは、渡さなければ前の起動の値を引き継ぐ (--level を渡すと、model と effort は対応表から
         引き直す。--cli で別 CLI へ切り替えたときは前の CLI の
         model を引き継がず、新 CLI 向けの hub.toml [child.<cli>].model があればそれを使う。--pack か --synced を渡すと pack は渡したものだけ。
         effort は控えに前の値が無ければ high、cli は空なら claude。--no-effort-cap が無ければ hub.toml の max_effort で上限キャップする)
         herdr-app の無いマシンでは、前の端末を消すのを新しい端末が space に入った後にし (space を空にしない。立てられなければ
         前の端末は終えたまま残す)、space の名前を前と同じにする
         前の端末を終える前に、その端末が立てた端末 (孫) を探して知らせる (残った孫の親は消えた端末のままになり、herdr-app の
         Agents 欄の木で新しい子の下に出ない)。子が working か、前の端末と一緒に終わる孫 (--outlive-parent なしで立てた端末) が
         いれば止まる (--force で進む)。孫を探せなくても止めない。
         前の端末の見ていない解説動画の印 (🎬✅) は新しい端末へ引き継ぐ。作りかけの印 (🎬⏳) があり、前の端末の Claude が
         動いていれば止まる (前の端末を終えると作るのが止まる。--force なら引き継がずに立て直す)
rules    ハブ PC 上のローカルルール (hub.toml の [child]・[handoff] と child-rules.md) を表示し、有効な child-rules.md の SHA-256 を確認済みとして
         記録する。--path で 2 ファイルの絶対パスを表示し、--init で無いファイルだけを作る (hub.toml は全部コメントの雛形、child-rules.md は
         dotfiles の既定)。hc・Orca 共通
         rules sync は、前に配った版・dotfiles の既定・ローカルを比べて child-rules.md を配る。手で直していなければ既定で書き換え、ローカル
         だけが変わっていれば残し、両方が変わっていれば何も書かずに差分と取り込み方を出す (終了コード 3)。--force は既定を取り込む
         (ローカルの変更は child-rules.md.dotfiles-bak-<日時> に退避)。--accept-local はローカルを残し、今の既定を反映済みにする
         (手で両方をマージした後も)。--check は見るだけ、--dry-run はすることを出すだけ。--source が無ければ、この exe に埋めた既定を使う。
         判定は state= の行に出る (missing・same・record・outdated・kept-local・conflict)
ls       この会話 (親のチケット) の子を並べる (--all で片付けた子も)
send     子に文を送る (hc send。子が確認の画面で止まっていれば断られる)。送る前に hc get の状態の報告 (OSC 7501) と
         前面のプロセスで、子の端末で Claude が動いているかを確かめ、動いていない (Claude が終わって shell に戻った)・
         確かめられないなら送らずに終了コード 1 (shell が文を 1 行ずつコマンドとして打たないように)。
         送った後に画面 (hc read --lines 0) を読み、送った文が入力欄に残っていれば Enter だけを入れ直す (Windows の Codex は、
         貼った文に続く Enter を改行として飲み込むことがある)。入力欄は最後のプロンプトの行 (› ❯ >) から下で、送った文の末尾か、
         長い文の貼り付けの置き字 ([Pasted …) があれば残っているとみる。確認の画面 (blocked) では押さず、押すのは 2 回までで、
         文は送り直さない。2 回押しても残っていれば終了コード 1 (送り直さずに画面を見る)。
         --no-agent-check はこの 2 つの確かめを飛ばす (わざと shell に送るときだけ)。report も親に同じ確かめをする
read     子の画面と履歴を読む (--lines は画面の上の履歴の行数。0 は画面だけ。既定 120)
cleanup  子の PR が merge 済み・worktree に変更が無い・孫がいない・働いていないのを確かめてから、hc kill → hc rm →
         space を閉じる → worktree と branch を消す (hc send の /exit は札で包まれて効かないので送らない)。
         herdr-app の無いマシンでは space.close を打たず、子の端末を消した後に herdr-app が space を消すのを待ち、残っていて
         中にほかの生きた端末が無ければ hc の doc herdr-app から消す。子の space に子のほかの端末 (ユーザーが開いた shell
         など) がいれば片付けない (--force なら、その端末と space を残して進む)。
         作業の branch は worktree の今の branch (detached なら reflog の直前の branch)。分からなければ --branch で渡す。
         控えに repo の無い子 (--checkout・--dir で立てた子) の PR は、--repo と --branch で渡せば確かめる。
         子の見ていない解説動画の印 (🎬✅) は、子を終える前にこの会話の端末 (hc の端末の外なら子の hc の親) へ移す
         (ユーザーが見るまで親の行に出る)。作りかけの印 (🎬⏳) があり、子の Claude が動いていれば片付けない (--force なら捨てる)。
         立てられなかった子は、控えだけを片付ける

親のチケットは、この端末の label pjp.ticket (pjp mark name で付く)、--ticket、どちらも無ければこの端末の住所で決める。
PowerShell では ~ を引用符で囲む ('~/h')。囲まないと Windows のホームに替わる。

子のマシンは --on (local はこのマシン、wsl は手元の WSL、auto は自動)、無ければ ~/.config/pjp/hub.toml の default_machine (同じ値)、
それも無ければ自動で選ぶ。手元の WSL は hc machine ls の --via の machine で、そのコマンドが wsl.exe のもの (名前は見ない)。wsl は
それが 1 つならそれ、2 つ以上なら名前が wsl のものを選び、無い・決まらない・connected でなければ止まる (無ければ足し方を出す:
hc machine add --via 'wsl.exe -d <ディストリビューション> --cd ~ -e bash -lc' --name <名前>。名前は自由)。local・wsl・auto は
machine の名前より先に語として読む (名前が wsl の SSH 先は --on wsl では選ばない)。
自動は hc machine ls の machine を SSH 先 → 手元の WSL の順に見る。
connected の machine を hc exec 1 回で測り (uname -s・nproc・/proc/loadavg・MemAvailable と、子の worktree を置く ~/.herdr/worktrees
(無ければ $HOME) の df -Pk)、Linux の machine を空きコア (コア数 - 1 分の負荷) の多い順 (同じなら空きメモリの多い順) に並べて、子を
立てるアカウントの用意 (--repo の子は checkout か ghq も) がある最初の machine を選ぶ。[auto] の last に書いた machine は、同じ種類の
中で書いていない machine の後ろに書いた順に回す (空きコアの順より先に効き、種類はまたがない)。SSH 先は空きコア 1・空きメモリ 4 GiB・
ディスクの空き 10% 以上の所だけを使い、使える SSH 先が無ければ WSL に落ちる (下限は SSH 先だけに効き、WSL は負荷によらず使う。
ディスクを測れない machine は、ディスクの下限を見ずに使い、そう出す)。選んだマシンと測った値・外したわけは出力の頭に出て、選んだマシンと値は
note 用の行にも出る (--dry-run でも測って選ぶ)。WSL でしか動かない作業 (WSL の中を直す・Windows の WSL に依る) は --on wsl、
既にあるパスを --dir で渡す子は --on で渡す。--checkout は --on が要る (自動でよければ --on auto。同じパスのほかのマシンの repo を
選びうるため)。restart・cleanup は立てたときのマシン (wsl で選んだなら、その machine の名前) を使う。hub.toml で変えられる:
  default_machine = \"auto\"     # 省いても自動。machine の名前・local・wsl なら、それに決める
  [auto]
  order = [\"ssh\", \"wsl\"]      # 見る順 (ssh・wsl・local。local はこのマシンで、Linux のハブ向け。WSL を先にすると WSL を毎回選ぶ)
  exclude = [\"host-a\"]          # 選ばない machine の名前 (語は読まない。WSL を見ないなら order から wsl を外す)
  last = [\"small-disk\"]        # 同じ種類の中で後回しにする machine の名前 (書いた順に後ろへ。ほかが使えなければ選ぶ)
  min_free_cores = 1           # SSH 先の空きコアの下限
  min_free_mem_gib = 4         # SSH 先の空きメモリの下限 (GiB)
  min_free_disk_percent = 10   # SSH 先のディスクの空きの下限 (全体に対する %。0〜100)
  [child]
  default_cli = \"inherit\"      # inherit | claude | agy | codex
  default_effort = \"high\"      # low | medium | high | xhigh | max
  max_effort = \"max\"           # 明示 --effort にも効く上限キャップ (--no-effort-cap で外せる)
  default_account = \"inherit\"  # inherit | default | <アカウント名> (claude のみ。agy・codex では無視)
  [child.claude]               # [child.agy]・[child.codex] も同じ鍵 (default_effort・max_effort・model)
  default_effort = \"high\"
  max_effort = \"max\"
  model = \"claude-opus-5-6\"
  [levels.L3]                  # 性能レベルの対応表を、この PC だけ替える (替えるマスだけを、model と effort の両方で。L1〜L4)
  claude = { model = \"claude-opus-5-6\", effort = \"xhigh\" }
";

/// `pjp child …` (args は道具の名前を除いたもの)。終了コードを返す。
pub fn main(r: &dyn Runner, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let result = run(r, args, out, err);
    exit::report("pjp child", result, err)
}

fn run(r: &dyn Runner, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let Some((sub, rest)) = args.split_first() else {
        let _ = write!(err, "{USAGE}");
        return Ok(CONFIG);
    };
    if crate::orca::active(r)
        && matches!(
            sub.as_str(),
            "new" | "restart" | "ls" | "send" | "read" | "report" | "cleanup"
        )
    {
        // Orca の会話 (HC_TERMINAL_ID が無く ORCA_WORKTREE_ID がある): 子は Orca の worktree と mail で扱う
        return crate::orca::child::run(r, sub, rest, out, err);
    }
    match sub.as_str() {
        "-h" | "--help" => {
            let _ = write!(out, "{USAGE}");
            Ok(exit::OK)
        }
        "new" => new::new(r, rest, out, err),
        "restart" => new::restart(r, rest, out, err),
        "rules" => rules::cmd(r, rest, out, err),
        "ls" => misc::ls(r, rest, out),
        "send" => misc::send(r, rest, out),
        "read" => misc::read(r, rest, out),
        "report" => misc::report(r, rest, out),
        "cleanup" => cleanup::cleanup(r, rest, out, err),
        "env" => env_exec(rest, out),
        "rm-worktree" => crate::orca::rm::run(r, rest, out),
        _ => Err(Error::config(format!(
            "知らないサブコマンドです: {sub} (new・restart・rules・ls・send・read・report・cleanup・env・rm-worktree。pjp child --help)"
        ))),
    }
}

/// 子で動かす CLI (`--cli claude|agy|codex`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cli {
    Claude,
    Agy,
    Codex,
}

impl Cli {
    pub(super) fn from_flag(v: &str) -> Result<Self> {
        match v {
            "claude" => Ok(Self::Claude),
            "agy" => Ok(Self::Agy),
            "codex" => Ok(Self::Codex),
            _ => Err(Error::config(format!(
                "--cli は claude・agy・codex のどれかにする ({v} は受けない)"
            ))),
        }
    }

    /// 控えの列 `cli` から読む (既存の 19 列の控えの空は `claude`)。
    pub(super) fn from_ledger(v: &str) -> Self {
        match v {
            "agy" => Self::Agy,
            "codex" => Self::Codex,
            _ => Self::Claude,
        }
    }

    /// 控えの列 `cli` に書く値。
    pub(super) fn ledger_value(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
        }
    }

    /// コマンド名 (`claude`・`agy`・`codex`)。
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
        }
    }

    /// 出力メッセージに使う呼び名 (`Claude`・`agy`・`codex`)。
    pub(super) fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
        }
    }

    /// `pjp child ls` の行に足す印 (既定の `claude` は出さない)。
    pub(super) fn ls_suffix(self) -> &'static str {
        match self {
            Self::Claude => "",
            Self::Agy => "  cli agy",
            Self::Codex => "  cli codex",
        }
    }
}

impl From<Cli> for HubCli {
    fn from(cli: Cli) -> Self {
        match cli {
            Cli::Claude => Self::Claude,
            Cli::Agy => Self::Agy,
            Cli::Codex => Self::Codex,
        }
    }
}

/// `pjp child env` の解析結果。
#[derive(Debug, PartialEq, Eq)]
struct EnvSpec<'a> {
    unsets: Vec<&'a str>,
    sets: Vec<(&'a str, &'a str)>,
    program: &'a str,
    rest: &'a [String],
}

/// `pjp child env [-u NAME]... [KEY=VALUE]... [--] <PROGRAM> [ARGS...]` の引数を解析する。
fn parse_env_spec(args: &[String]) -> Result<EnvSpec<'_>> {
    let mut unsets: Vec<&str> = Vec::new();
    let mut sets: Vec<(&str, &str)> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            i += 1;
            break;
        }
        if a == "-u" {
            let name = args
                .get(i + 1)
                .map(String::as_str)
                .filter(|n| !n.is_empty())
                .ok_or_else(|| Error::config("env: -u に変数名が要る"))?;
            unsets.push(name);
            i += 2;
            continue;
        }
        if let Some((k, v)) = a.split_once('=')
            && !k.is_empty()
        {
            sets.push((k, v));
            i += 1;
            continue;
        }
        break;
    }
    let Some((program, rest)) = args[i..].split_first() else {
        return Err(Error::config(
            "env: 起こすコマンドを渡す (pjp child env [-u NAME]... [KEY=VAL]... -- <コマンド> [引数...])",
        ));
    };
    Ok(EnvSpec {
        unsets,
        sets,
        program,
        rest,
    })
}

/// `pjp child env [-u NAME]... [KEY=VALUE]... [--] <PROGRAM> [ARGS...]` の引数を [`pjp_core::process::Cmd`] に組み立てる。
fn parse_env_cmd(args: &[String]) -> Result<pjp_core::process::Cmd> {
    let spec = parse_env_spec(args)?;
    let mut cmd = pjp_core::process::Cmd::new(spec.program).args(spec.rest);
    for k in spec.unsets {
        cmd = cmd.env_remove(k);
    }
    for (k, v) in spec.sets {
        cmd = cmd.env(k, v);
    }
    Ok(cmd)
}

/// `pjp child env`: 環境変数を付け外しして子コマンドに置き換わる (Windows の `--on local` で shell を挟まずに env を渡す)。
fn env_exec(args: &[String], out: &mut dyn Write) -> Result<u8> {
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    let cmd = parse_env_cmd(args)?;
    match pjp_core::process::exec_replace(&cmd) {
        Ok(never) => match never {},
        Err(e) => Err(e),
    }
}

/// `--help` なら使い方を出して true。
fn help(parsed: &crate::args::Parsed, out: &mut dyn Write) -> bool {
    if parsed.help() {
        let _ = write!(out, "{USAGE}");
    }
    parsed.help()
}

/// この端末 (`HC_TERMINAL_ID`) を読む。hc の端末の外なら None。
fn this_terminal(r: &dyn Runner, hc: &Hc<'_>) -> Result<Option<(String, Value)>> {
    let Some(id) = r.env("HC_TERMINAL_ID") else {
        return Ok(None);
    };
    let term = hc
        .get(&id)?
        .ok_or_else(|| Error::failure(format!("hc にこの端末 ({id}) がありません")))?;
    Ok(Some((id, term)))
}

/// 親のチケット (控えの名前) を決める: `--ticket` → この端末の label `pjp.ticket` → `t-<この端末の住所>`。
fn ledger_key(r: &dyn Runner, hc: &Hc<'_>, ticket: Option<&str>) -> Result<String> {
    if let Some(t) = ticket {
        return Ok(t.to_owned());
    }
    match this_terminal(r, hc)? {
        Some((id, term)) => Ok(label_of(&term, "pjp.ticket")
            .map_or_else(|| crate::ledger::terminal_key(&id), str::to_owned)),
        None => Err(Error::config(
            "親のチケットが分かりません (hc の端末の中で打つか、--ticket TKT-n を付ける)",
        )),
    }
}

/// 親のチケットの控えを開く (既に読んだ `this_terminal` の答えを渡すと `hc get` を繰り返さない)。
fn open_ledger_with(
    r: &dyn Runner,
    hc: &Hc<'_>,
    ticket: Option<&str>,
    me: Option<(&str, &Value)>,
) -> Result<(Ledger, String)> {
    let key = match (ticket, me) {
        (Some(t), _) => t.to_owned(),
        (None, Some((id, term))) => label_of(term, "pjp.ticket")
            .map_or_else(|| crate::ledger::terminal_key(id), str::to_owned),
        (None, None) => ledger_key(r, hc, None)?,
    };
    let ledger = Ledger::open(&r.state_dir()?.join("children"), &key)?;
    Ok((ledger, key))
}

/// 親のチケットの控えを開く。
fn open_ledger(r: &dyn Runner, hc: &Hc<'_>, ticket: Option<&str>) -> Result<(Ledger, String)> {
    open_ledger_with(r, hc, ticket, None)
}

/// 控えから子を引く。
fn find_child(ledger: &Ledger, letter: &str) -> Result<Row> {
    ledger.find(letter)?.ok_or_else(|| {
        Error::failure(format!(
            "子 {} は控えにありません ({}。pjp child ls で確かめる)",
            letter.to_ascii_uppercase(),
            ledger.path().display()
        ))
    })
}

/// 文のファイルを読む (UTF-8。BOM・UTF-16 の BOM も受ける。PowerShell 5 の Out-File は UTF-16)。
pub(crate) fn read_text_file(path: &str) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(format!("{path} を読めません"), &e))?;
    let utf16 = |be: bool, rest: &[u8]| -> String {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| {
                if be {
                    u16::from_be_bytes(p)
                } else {
                    u16::from_le_bytes(p)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => utf16(false, rest),
        [0xFE, 0xFF, rest @ ..] => utf16(true, rest),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec())
            .map_err(|_| Error::failure(format!("{path} は UTF-8 ではありません")))?,
        _ => String::from_utf8(bytes)
            .map_err(|_| Error::failure(format!("{path} は UTF-8 ではありません")))?,
    };
    Ok(text.replace("\r\n", "\n"))
}

/// コマンドラインの長さの上限 (UTF-16 の単位)。Windows は約 32,767 字 (spec §4)。hc のほかの引数の分を残す。
pub const CMDLINE_LIMIT: usize = 30_000;

/// hc に渡す引数の長さを確かめる (Windows のコマンドラインに収まるか。Linux でも同じ上限で断る)。
fn check_cmdline(args: &[String], what: &str) -> Result<()> {
    // 1 引数ごとに、区切りの空白と囲む引用符の 3 字に加え、Windows で逃がす `"` (→ `\"`) と `\` (引用符の前で倍になる) の分を数える
    let total: usize = args
        .iter()
        .map(|a| a.encode_utf16().count() + 3 + a.matches(['"', '\\']).count())
        .sum();
    if total > CMDLINE_LIMIT {
        return Err(Error::config(format!(
            "{what}が長すぎます (コマンドラインが約 {total} 字。{CMDLINE_LIMIT} 字まで)。短くするか、2 つに分けて後半を pjp child send で送る"
        )));
    }
    Ok(())
}

/// 子のマシンのパスを決める: `~`・`~/…` は子のマシンの HOME に。Unix は `/…`、Windows はドライブ名 (`C:\…`・`C:/…`) や
/// UNC (`\\…`) をそのまま受ける。相対パスや OS と合わないパスは断る。
fn remote_path(path: &str, home: &str, windows: bool) -> Result<String> {
    if windows {
        let home = home.trim_end_matches(['\\', '/']);
        if path == "~" {
            return Ok(home.to_owned());
        }
        if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix(r"~\")) {
            let rest = rest.trim_start_matches(['/', '\\']).replace('/', "\\");
            return Ok(format!("{home}\\{rest}"));
        }
        let has_drive = path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && path.as_bytes().get(1) == Some(&b':')
            && matches!(path.as_bytes().get(2), Some(b'\\' | b'/'));
        let is_unc = path.starts_with(r"\\");
        if has_drive || is_unc {
            return Ok(path.replace('/', "\\"));
        }
        return Err(Error::config(format!(
            "{path} は Windows のパスではありません (C:\\… か '~/…' で渡す)"
        )));
    }
    if path == "~" {
        return Ok(home.to_owned());
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return Ok(format!(
            "{}/{}",
            home.trim_end_matches('/'),
            rest.trim_start_matches('/')
        ));
    }
    let windows_like = path.contains('\\') || path.as_bytes().get(1) == Some(&b':');
    if path.starts_with('/') && !windows_like {
        return Ok(path.to_owned());
    }
    Err(Error::config(format!(
        "{path} は子のマシンのパスではありません (/… か '~/…' で渡す。PowerShell では ~ を引用符で囲む)"
    )))
}

/// agy の skill の置き場 (子のマシンの HOME からの相対)。
const AGY_SKILLS: &str = ".gemini/config/skills";

/// 子のマシンで、HOME・claude と素の claude の資格情報の有無・agy・codex・~/.gemini・agy の一覧に戻せる pack・認証・ghq・git-gh・PR の既定の Assignee・claude-account・(repo の) checkout を 1 回で探る `sh` の script の頭。$1 は `owner/repo` (無ければ空)。
const PROBE_HEAD: &str = r#"printf 'home=%s\n' "$HOME"
c=$(command -v claude 2>/dev/null) || c=
if [ -z "$c" ]; then
  for cand in \
    "$HOME/.nix-profile/bin/claude" \
    "$HOME/.local/state/nix/profiles/profile/bin/claude" \
    "$HOME/.local/share/mise/installs/claude/latest/claude"; do
    if [ -x "$cand" ]; then
      c="$cand"
      break
    fi
  done
fi
printf 'claude=%s\n' "$c"
if [ -s "$HOME/.claude/.credentials.json" ]; then printf 'claude_login=1\n'; fi
a=$(command -v agy 2>/dev/null) || a=
if [ -z "$a" ]; then
  for cand in \
    "$HOME/.local/share/mise/shims/agy" \
    "$HOME/.local/share/mise/installs/aqua-google-antigravity-antigravity-cli/latest/agy" \
    "$HOME/.local/bin/agy"; do
    if [ -x "$cand" ]; then
      a="$cand"
      break
    fi
  done
fi
printf 'agy=%s\n' "$a"
if [ -d "$HOME/.gemini" ]; then printf 'gemini_dir=1\n'; fi
for d in "$HOME"/.gemini/config/skills/pjp-pack-*/.agents/skills; do
  if [ -d "$d" ]; then
    d=${d%/.agents/skills}
    printf 'agy_pack=%s\n' "${d##*/pjp-pack-}"
  fi
done
if [ -s "$HOME/.gemini/antigravity-cli/jetski_state.pbtxt" ] || [ -n "${GEMINI_API_KEY:-}" ] || [ -n "${AGY_ADC_AUTH:-}" ]; then
  printf 'agy_auth=1\n'
fi
x=$(command -v codex 2>/dev/null) || x=
if [ -z "$x" ]; then
  for cand in \
    "$HOME/.nix-profile/bin/codex" \
    "$HOME/.local/state/nix/profiles/profile/bin/codex" \
    "$HOME/.local/share/mise/shims/codex" \
    "$HOME/.local/bin/codex"; do
    if [ -x "$cand" ]; then
      x="$cand"
      break
    fi
  done
fi
printf 'codex=%s\n' "$x"
if [ -s "${CODEX_HOME:-$HOME/.codex}/auth.json" ] || [ -s "$HOME/.codex/auth.json" ] || [ -n "${OPENAI_API_KEY:-}" ]; then
  printf 'codex_auth=1\n'
fi
g=$(command -v ghq 2>/dev/null) || g=
printf 'ghq=%s\n' "$g"
printf 'gitgh=%s\n' "$(command -v git-gh 2>/dev/null)"
pa=${PJP_PR_ASSIGNEE:-}
if [ -z "$pa" ] && [ -f "$HOME/.local/state/dotfiles/pr-assignee.json" ]; then
  pa=$(sed -n 's/.*"assignee"[ \t]*:[ \t]*"\([^"]*\)".*/\1/p' "$HOME/.local/state/dotfiles/pr-assignee.json" | head -n 1)
fi
printf 'pr_assignee=%s\n' "$pa"
"#;

/// [`PROBE_HEAD`] と claude-account の断片の後ろ。
const PROBE_TAIL: &str = r#"if [ -n "$1" ] && [ -n "$g" ]; then
  printf 'checkout=%s\n' "$(ghq list -p --exact "$1" 2>/dev/null | head -n 1)"
fi
"#;

/// 子のマシンを 1 回で探る script (頭・claude-account の場所 ([`account::CLAUDE_ACCOUNT_PROBE`])・後ろ)。
fn probe_script() -> String {
    format!("{PROBE_HEAD}{}{PROBE_TAIL}", account::CLAUDE_ACCOUNT_PROBE)
}

/// 子のマシンを探った結果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Probe {
    home: String,
    claude: String,
    /// 素の claude の `/login` の資格情報 (`~/.claude/.credentials.json`) があるか。
    claude_login: bool,
    /// `agy` の実行ファイル。無ければ空。
    agy: String,
    /// `~/.gemini` ディレクトリがあるか。
    gemini_dir: bool,
    /// `agy --add-dir` で一覧に戻せる pack (skill の置き場の入口 `pjp-pack-<pack>` の中に `.agents/skills` があるもの)。
    agy_packs: Vec<String>,
    /// `agy` がログイン済み (または API キー・ADC 認証の env がある) か。
    agy_auth: bool,
    /// `codex` の実行ファイル。無ければ空。
    codex: String,
    /// `codex` がログイン済み (`~/.codex/auth.json` または `OPENAI_API_KEY`) か。
    codex_auth: bool,
    ghq: String,
    /// `git gh` (dotfiles の git-gh) の場所。無ければ空。
    git_gh: String,
    /// 子のマシンの claude-account の場所。無ければ空 (素の claude の子の用意を確かめない)。
    claude_account: String,
    /// 子のマシンで PR を作るときの既定の Assignee (`PJP_PR_ASSIGNEE` か、dotfiles が書く `~/.local/state/dotfiles/pr-assignee.json` の
    /// `assignee`)。無ければ空。agy・Codex の子の起動の env に渡す ([`pr_assignee_env`])。
    pr_assignee: String,
    checkout: String,
    /// 子のマシンが Windows か (`--on local` でハブが Windows のとき)。
    windows: bool,
}

/// Windows ローカル (`m.is_none() && r.windows()`) で `agy.exe` の場所を探す (PATH → `%USERPROFILE%\.local\bin\agy.exe`)。
fn local_windows_agy(r: &dyn Runner, home: &str) -> String {
    if let Some(p) = r.which("agy") {
        return p.to_string_lossy().into_owned();
    }
    if !home.is_empty() {
        let fallback = std::path::Path::new(home)
            .join(".local")
            .join("bin")
            .join("agy.exe");
        if fallback.is_file() {
            return fallback.to_string_lossy().into_owned();
        }
    }
    String::new()
}

/// Windows ローカル (`m.is_none() && r.windows()`) で `codex.exe` の場所を探す (PATH → `%LOCALAPPDATA%\Microsoft\WinGet\Links\codex.exe`)。
fn local_windows_codex(r: &dyn Runner, home: &str) -> String {
    if let Some(p) = r.which("codex") {
        return p.to_string_lossy().into_owned();
    }
    let local_app_data = r
        .env("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            (!home.is_empty()).then(|| std::path::Path::new(home).join("AppData").join("Local"))
        });
    if let Some(base) = local_app_data {
        let fallback = base
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join("codex.exe");
        if fallback.is_file() {
            return fallback.to_string_lossy().into_owned();
        }
    }
    String::new()
}

/// Windows ローカル (`m.is_none() && r.windows()`) で、dotfiles の Windows の runner が置く exe (`claude-<名前>`・`claude-account`) の
/// 場所を探す (PATH → `%LOCALAPPDATA%\dotfiles\bin\<name>.exe`)。runner は置き場をユーザーの PATH に足すが、足す前に立てた
/// herdr-app (とその中のハブ) の PATH には入っていないので、置き場も見る。見つけたら絶対パスを返す (hc の core の PATH に頼らずに起こせる)。
/// 無ければ空。
pub(super) fn local_windows_dotfiles_exe(r: &dyn Runner, home: &str, name: &str) -> String {
    if let Some(p) = r.which(name) {
        return p.to_string_lossy().into_owned();
    }
    let local_app_data = r
        .env("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            (!home.is_empty()).then(|| std::path::Path::new(home).join("AppData").join("Local"))
        });
    if let Some(base) = local_app_data {
        let fallback = base
            .join("dotfiles")
            .join("bin")
            .join(format!("{name}.exe"));
        if fallback.is_file() {
            return fallback.to_string_lossy().into_owned();
        }
    }
    String::new()
}

/// ハブ手元 (`local`) にログイン済みの `agy` があるか (`auto` が SSH/WSL で選べなかったときの案内に使う)。
pub(super) fn has_local_agy(r: &dyn Runner) -> bool {
    let home = r
        .env("USERPROFILE")
        .or_else(|| r.env("HOME"))
        .unwrap_or_default();
    let has_bin = if r.which("agy").is_some() {
        true
    } else if home.is_empty() {
        false
    } else {
        let base = std::path::Path::new(&home);
        if r.windows() {
            base.join(".local").join("bin").join("agy.exe").is_file()
        } else {
            [
                ".local/share/mise/shims/agy",
                ".local/share/mise/installs/aqua-google-antigravity-antigravity-cli/latest/agy",
                ".local/bin/agy",
            ]
            .iter()
            .any(|rel| {
                rel.split('/')
                    .fold(base.to_path_buf(), |p, c| p.join(c))
                    .is_file()
            })
        }
    };
    has_bin && local_agy_auth(r, &home)
}

/// ハブ手元 (`local`) にログイン済みの `codex` があるか (`auto` が SSH/WSL で選べなかったときの案内に使う)。
pub(super) fn has_local_codex(r: &dyn Runner) -> bool {
    let home = r
        .env("USERPROFILE")
        .or_else(|| r.env("HOME"))
        .unwrap_or_default();
    let has_bin = if r.windows() {
        !local_windows_codex(r, &home).is_empty()
    } else if r.which("codex").is_some() {
        true
    } else if home.is_empty() {
        false
    } else {
        let base = std::path::Path::new(&home);
        [
            ".nix-profile/bin/codex",
            ".local/state/nix/profiles/profile/bin/codex",
            ".local/share/mise/shims/codex",
            ".local/bin/codex",
        ]
        .iter()
        .any(|rel| {
            rel.split('/')
                .fold(base.to_path_buf(), |p, c| p.join(c))
                .is_file()
        })
    };
    has_bin && local_codex_auth(r, &home)
}

/// ハブ手元 (`local`) に、素の claude の `/login` の資格情報があるか。
fn local_claude_login(home: &str) -> bool {
    let file = std::path::Path::new(home)
        .join(".claude")
        .join(".credentials.json");
    std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// ハブ手元 (`local`) に `agy` のログイン済みの印 (`jetski_state.pbtxt`・`GEMINI_API_KEY`・`AGY_ADC_AUTH`) があるか。
fn local_agy_auth(r: &dyn Runner, home: &str) -> bool {
    if r.env("GEMINI_API_KEY").is_some() || r.env("AGY_ADC_AUTH").is_some() {
        return true;
    }
    if home.is_empty() {
        return false;
    }
    let state = std::path::Path::new(home)
        .join(".gemini")
        .join("antigravity-cli")
        .join("jetski_state.pbtxt");
    std::fs::metadata(state).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// ハブ手元 (`local`) で PR を作るときの既定の Assignee (`PJP_PR_ASSIGNEE` → `%USERPROFILE%\.local\state\dotfiles\pr-assignee.json` の
/// `assignee`)。無ければ空。
fn local_pr_assignee(r: &dyn Runner, home: &str) -> String {
    if let Some(v) = r.env("PJP_PR_ASSIGNEE").filter(|v| !v.is_empty()) {
        return v;
    }
    if home.is_empty() {
        return String::new();
    }
    let path = std::path::Path::new(home)
        .join(".local")
        .join("state")
        .join("dotfiles")
        .join("pr-assignee.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["assignee"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// agy・Codex の子の起動の env に足す `PJP_PR_ASSIGNEE=<値>` (0 か 1 つ)。Claude Code の子は settings.json の env で受けるので要らない。
/// agy・Codex には設定の env 欄が無く、hc の端末の env にも無いマシン (Windows・login の取り込みをしないマシン) では、env だけを
/// 見る skill `pjp-gh-pr-create` が既定の Assignee を引けない (hook pr-assignee-nudge は pr-assignee.json も自分で読む)。値は dotfiles と同じ形 (`@me` か GitHub のユーザー名) の
/// ときだけ渡す (ほかは捨てる。env の 1 つの引数なので shell の字にはならない)。
pub(super) fn pr_assignee_env(assignee: &str) -> Vec<String> {
    let user_ok = |s: &str| {
        let b = s.as_bytes();
        !b.is_empty()
            && b.len() <= 39
            && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
            && b[0] != b'-'
            && b[b.len() - 1] != b'-'
    };
    if assignee == "@me" || user_ok(assignee) {
        vec![format!("PJP_PR_ASSIGNEE={assignee}")]
    } else {
        Vec::new()
    }
}

/// ハブ手元 (`local`) に `codex` のログイン済みの印 (`~/.codex/auth.json`・`OPENAI_API_KEY`) があるか。
fn local_codex_auth(r: &dyn Runner, home: &str) -> bool {
    if r.env("OPENAI_API_KEY").is_some() {
        return true;
    }
    if let Some(codex_home) = r.env("CODEX_HOME") {
        let auth = std::path::Path::new(&codex_home).join("auth.json");
        if std::fs::metadata(auth).is_ok_and(|m| m.is_file() && m.len() > 0) {
            return true;
        }
    }
    if home.is_empty() {
        return false;
    }
    let auth = std::path::Path::new(home).join(".codex").join("auth.json");
    std::fs::metadata(auth).is_ok_and(|m| m.is_file() && m.len() > 0)
}

fn probe(r: &dyn Runner, hc: &Hc<'_>, machine: Option<&str>, repo: &str) -> Result<Probe> {
    if machine.is_none() && r.windows() {
        return probe_local_windows(r, hc, repo);
    }
    let script = probe_script();
    let out = hc.exec(machine, None, 60, &["sh", "-c", &script, "sh", repo])?;
    if !out.ok() {
        return Err(Error::failure(format!(
            "子のマシン ({}) を探れません: {}",
            machine.unwrap_or("local"),
            out.why()
        )));
    }
    let mut p = Probe::default();
    for line in out.stdout.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let v = v.trim().to_owned();
            match k {
                "home" => p.home = v,
                "claude" => p.claude = v,
                "claude_login" => p.claude_login = v == "1",
                "agy" => p.agy = v,
                "gemini_dir" => p.gemini_dir = v == "1",
                "agy_pack" => p.agy_packs.push(v),
                "agy_auth" => p.agy_auth = v == "1",
                "codex" => p.codex = v,
                "codex_auth" => p.codex_auth = v == "1",
                "ghq" => p.ghq = v,
                "gitgh" => p.git_gh = v,
                "pr_assignee" => p.pr_assignee = v,
                "claude-account" => p.claude_account = v,
                "checkout" => p.checkout = v,
                _ => {}
            }
        }
    }
    if p.home.is_empty() {
        return Err(Error::failure("子のマシンの HOME が分かりません"));
    }
    Ok(p)
}

/// Windows ローカル (`--on local`) の探り (`sh` に頼らず env・PATH・fs・`hc exec -- ghq` で読む)。
fn probe_local_windows(r: &dyn Runner, hc: &Hc<'_>, repo: &str) -> Result<Probe> {
    let home = r
        .env("USERPROFILE")
        .or_else(|| r.env("HOME"))
        .ok_or_else(|| Error::failure("このマシン (local) の USERPROFILE が分かりません"))?;
    let path_str = |name: &str| {
        r.which(name)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let ghq = path_str("ghq");
    let checkout = if !repo.is_empty() && !ghq.is_empty() {
        let out = hc.exec(None, None, 60, &["ghq", "list", "-p", "--exact", repo])?;
        if out.ok() {
            out.stdout
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or_default()
                .to_owned()
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    Ok(Probe {
        claude: path_str("claude"),
        claude_login: local_claude_login(&home),
        agy: local_windows_agy(r, &home),
        gemini_dir: std::path::Path::new(&home).join(".gemini").is_dir(),
        agy_packs: local_agy_packs(&home),
        agy_auth: local_agy_auth(r, &home),
        codex: local_windows_codex(r, &home),
        codex_auth: local_codex_auth(r, &home),
        ghq,
        git_gh: path_str("git-gh"),
        pr_assignee: local_pr_assignee(r, &home),
        // 素の claude の子も、名前のアカウントの子も、これで用意を確かめる (`hc exec -- <claude-account> check <名前>`。sh は要らない)
        claude_account: local_windows_dotfiles_exe(r, &home, "claude-account"),
        checkout,
        home,
        windows: true,
    })
}

/// Windows ローカルの、`agy --add-dir` で一覧に戻せる pack ([`Probe::agy_packs`])。
fn local_agy_packs(home: &str) -> Vec<String> {
    let skills = std::path::Path::new(home).join(AGY_SKILLS);
    let Ok(entries) = std::fs::read_dir(skills) else {
        return Vec::new();
    };
    let mut packs: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join(".agents").join("skills").is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Some(name.strip_prefix(crate::pack::ENTRY_PREFIX)?.to_owned())
        })
        .collect();
    packs.sort();
    packs
}

/// `cli == agy` の子の用意 (`agy` の実行ファイルとログイン済みの印) を確かめる。
/// dotfiles が `~/.gemini/` を初回ログイン前から置くホストもあるため、ディレクトリの有無ではなく
/// `~/.gemini/antigravity-cli/jetski_state.pbtxt` (または `GEMINI_API_KEY`・`AGY_ADC_AUTH`) で未ログインを検知する。
fn ready_agy(m: Option<&str>, pr: &Probe) -> Result<account::Ready> {
    let machine = m.unwrap_or("local");
    if pr.agy.is_empty() {
        let where_ = if pr.windows {
            "PATH にも %USERPROFILE%\\.local\\bin\\agy.exe にも無い"
        } else {
            "PATH にも ~/.local/share/mise/shims/agy・~/.local/share/mise/installs/aqua-google-antigravity-antigravity-cli/latest/agy・~/.local/bin/agy にも無い"
        };
        return Err(Error::failure(format!(
            "子のマシン ({machine}) に agy が見つかりません ({where_})"
        )));
    }
    if !pr.agy_auth {
        return Err(Error::failure(format!(
            "子のマシン ({machine}) の agy はログインが完了していません (~/.gemini/antigravity-cli/jetski_state.pbtxt も GEMINI_API_KEY・AGY_ADC_AUTH も無い)。次のどちらかをしてから打ち直す:\n  \
             - 子のマシンの端末で agy を一度起動してログインする (ユーザーの手)\n  \
             - --cli claude で Claude Code の子を立てる"
        )));
    }
    Ok(account::Ready {
        program: pr.agy.clone(),
        checked: true,
        note: None,
    })
}

/// `cli == codex` の子の用意 (`codex` の実行ファイルとログイン済みの印) を確かめる。
/// 対話コマンドは叩かず、`~/.codex/auth.json` (空でないファイル) または `OPENAI_API_KEY` で未ログインを検知する。
fn ready_codex(m: Option<&str>, pr: &Probe) -> Result<account::Ready> {
    let machine = m.unwrap_or("local");
    if pr.codex.is_empty() {
        let where_ = if pr.windows {
            "PATH にも %LOCALAPPDATA%\\Microsoft\\WinGet\\Links\\codex.exe にも無い"
        } else {
            "PATH にも ~/.nix-profile/bin/codex・~/.local/state/nix/profiles/profile/bin/codex・~/.local/share/mise/shims/codex・~/.local/bin/codex にも無い"
        };
        return Err(Error::failure(format!(
            "子のマシン ({machine}) に codex が見つかりません ({where_})"
        )));
    }
    if !pr.codex_auth {
        return Err(Error::failure(format!(
            "子のマシン ({machine}) の codex はログインが完了していません (~/.codex/auth.json も OPENAI_API_KEY も無い)。次のどちらかをしてから打ち直す:\n  \
             - 子のマシンの端末で codex login を打ってログインする (ユーザーの手)\n  \
             - --cli claude か --cli agy で別エージェントの子を立てる"
        )));
    }
    Ok(account::Ready {
        program: pr.codex.clone(),
        checked: true,
        note: None,
    })
}

/// `hc exec` で git を打ち、落ちたら失敗にする。
fn git(hc: &Hc<'_>, machine: Option<&str>, timeout: u64, args: &[&str]) -> Result<String> {
    let mut argv = vec!["git"];
    argv.extend_from_slice(args);
    let out = hc.exec(machine, None, timeout, &argv)?;
    if !out.ok() {
        return Err(Error::failure(format!(
            "git {} が落ちました: {}",
            args.join(" "),
            out.why()
        )));
    }
    Ok(out.stdout)
}

/// GitHub との通信を gh の資格情報 (HTTPS) に向ける git の設定。dotfiles の `lib/git-via-gh.nix` と同じ組・同じ並び
/// (Claude の会話の env の `GIT_CONFIG_*` と、`git gh` が付けるもの)。`hc exec` の env にはどれも無いので、子のマシンで
/// GitHub へ出る git (fetch・ghq get) には、打つたびにこれを付ける (ユーザーの決まり 2026-11-16)。
const GH_GIT_CONFIG: [(&str, &str); 3] = [
    ("url.https://github.com/.insteadOf", "git@github.com:"),
    ("url.https://github.com/.insteadOf", "ssh://git@github.com/"),
    (
        "credential.https://github.com.helper",
        "!gh auth git-credential",
    ),
];

/// `git -c` で付けるとき、組の前に足す 1 組 (github.com の helper を空にする。`git gh`・`gh auth setup-git` と同じ形)。
/// 設定ファイルの別の helper (Windows の Git Credential Manager など) が gh より先に呼ばれないように。
const GH_HELPER_RESET: (&str, &str) = ("credential.https://github.com.helper", "");

/// 子のマシンの `repo` (checkout か worktree) で、GitHub へ出る git を gh の資格情報で打つ argv。`git gh` があれば
/// `git -C <repo> gh <args>`、無ければ同じ組を `git -c` で付ける (Windows の git も)。
fn gh_git_argv(pr: &Probe, repo: &str, args: &[&str]) -> Vec<String> {
    let mut argv: Vec<String> = vec!["git".into()];
    if pr.git_gh.is_empty() {
        for (k, v) in std::iter::once(GH_HELPER_RESET).chain(GH_GIT_CONFIG) {
            argv.extend(["-c".to_owned(), format!("{k}={v}")]);
        }
        argv.extend(["-C".to_owned(), repo.to_owned()]);
    } else {
        argv.extend(["-C".to_owned(), repo.to_owned(), "gh".to_owned()]);
    }
    argv.extend(args.iter().map(|a| (*a).to_owned()));
    argv
}

/// `agy` の子プロセスに渡す git の設定 (無署名 + GitHub HTTPS)。`agy` の `settings.json` には `env` 欄が無いため、
/// 起動時の環境変数で渡す (dotfiles の `win/runner/src/steps/claude_env.rs` の 5 組と同じ。空値の組は入れない)。
const AGY_GIT_CONFIG: [(&str, &str); 5] = [
    ("commit.gpgsign", "false"),
    ("tag.gpgsign", "false"),
    ("url.https://github.com/.insteadOf", "git@github.com:"),
    ("url.https://github.com/.insteadOf", "ssh://git@github.com/"),
    (
        "credential.https://github.com.helper",
        "!gh auth git-credential",
    ),
];

/// `agy` の子プロセスに渡す git 環境変数 (`K=V` の並び)。Windows では Git Credential Manager の窓を防ぐ
/// `GCM_INTERACTIVE=never` も足す。
pub(super) fn agy_git_env(windows: bool) -> Vec<String> {
    let mut env = vec![format!("GIT_CONFIG_COUNT={}", AGY_GIT_CONFIG.len())];
    for (i, (k, v)) in AGY_GIT_CONFIG.iter().enumerate() {
        env.push(format!("GIT_CONFIG_KEY_{i}={k}"));
        env.push(format!("GIT_CONFIG_VALUE_{i}={v}"));
    }
    if windows {
        env.push("GCM_INTERACTIVE=never".to_owned());
    }
    env
}

/// 中で git を呼ぶ道具 (ghq get) に同じ組を効かせる env (`GIT_CONFIG_COUNT`・`GIT_CONFIG_KEY_<n>`・`GIT_CONFIG_VALUE_<n>`)。
/// helper を空にする 1 組は入れない (Claude の会話の env と同じ。空の値を env で渡せるか確かめていない)。
/// Windows では `GCM_INTERACTIVE=never` も足す。
fn gh_git_env(windows: bool) -> Vec<String> {
    let mut env = vec![format!("GIT_CONFIG_COUNT={}", GH_GIT_CONFIG.len())];
    for (i, (k, v)) in GH_GIT_CONFIG.iter().enumerate() {
        env.push(format!("GIT_CONFIG_KEY_{i}={k}"));
        env.push(format!("GIT_CONFIG_VALUE_{i}={v}"));
    }
    if windows {
        env.push("GCM_INTERACTIVE=never".to_owned());
    }
    env
}

/// 打つ形の説明 (dry-run と落ちたときの文に添える)。
fn gh_git_how(pr: &Probe) -> &'static str {
    if pr.git_gh.is_empty() {
        "gh の資格情報を git -c で付ける"
    } else {
        "git gh で gh の資格情報を付ける"
    }
}

/// 子のマシンで GitHub へ出る操作 (fetch・ghq get) が落ちたときの文。どのマシンのどの repo のどの操作かと、確かめることと
/// 回避を添える。
fn gh_net_failure(machine: Option<&str>, what: &str, how: &str, out: &crate::hc::ExecOut) -> Error {
    Error::failure(format!(
        "子のマシン ({}) で {what} が落ちました ({how}): {}\n  \
         認証で落ちたなら、子のマシンで gh auth status (github.com にログインしているか) を確かめる。\n  \
         急ぐなら、子のマシンで checkout を用意し (fetch は git -C <checkout> gh fetch origin) worktree を手で切って \
         pjp child new --dir で立てる (片付けは pjp child cleanup <英字> --repo <owner/repo> --branch <作業の branch>)",
        machine.unwrap_or("local"),
        net_why(out)
    ))
}

/// 落ちたわけの 1 行。ghq は stderr の頭に進み具合 (`clone …`) を出すので、`fatal:` の行 (無ければ `error` を含む行) を選ぶ。
fn net_why(out: &crate::hc::ExecOut) -> String {
    let lines = || out.stderr.lines().map(str::trim);
    lines()
        .find(|l| l.starts_with("fatal:"))
        .or_else(|| lines().find(|l| l.contains("error")))
        .map_or_else(|| out.why(), str::to_owned)
}

/// 控えの子の端末を hc で引いた結果。
enum ChildTerm {
    /// 端末が無い (終わって消えた・まだ立っていない)。
    Missing,
    /// 同じ住所に別の端末がいる (core を立て直して住所が振り直されたなど)。わけを持つ。
    Other(String),
    /// 控えの子の端末。
    Ours(Value),
}

/// 控えの子の端末を引き、名前と英字の label が控えと合うかを確かめる (合わなければ触らない)。
fn child_terminal(hc: &Hc<'_>, row: &Row) -> Result<ChildTerm> {
    if row.terminal.is_empty() {
        return Ok(ChildTerm::Missing);
    }
    let Some(term) = hc.get(&row.terminal)? else {
        return Ok(ChildTerm::Missing);
    };
    let name = term["name"].as_str().unwrap_or_default();
    if !row.name.is_empty() && name != row.name {
        return Ok(ChildTerm::Other(format!(
            "{} の名前が {} で、控えの {} と違う",
            row.terminal,
            if name.is_empty() { "(なし)" } else { name },
            row.name
        )));
    }
    if let Some(letter) = label_of(&term, "pjp.letter")
        && letter != row.letter
    {
        return Ok(ChildTerm::Other(format!(
            "{} の英字の label が {letter} で、控えの {} と違う",
            row.terminal, row.letter
        )));
    }
    Ok(ChildTerm::Ours(term))
}

/// [`find_live_by_name`] を、見つかるまで [`FIND_TRIES`] 回打つ (間に [`FIND_WAIT`] 待つ)。host-a の hc は `hc run` に
/// 「registry persistence timed out; the operation may already have completed」を返すことがあり、そのときも端末は立っていた。
/// 一覧に出るのが遅れても、立った子の worktree を消さない (claude が消した worktree で動き続けないように)。hc が詰まって
/// 一覧そのものが遅いときに待ちを重ねないよう、探し直すのは探し始めてから [`FIND_BUDGET_SECS`] 秒のうちだけ。`exclude` の住所の
/// 端末 (`restart` で、終えただけでまだ消していない前の端末) は、立った子とみない。
fn find_live_soon(
    r: &dyn Runner,
    hc: &Hc<'_>,
    m: Option<&str>,
    name: &str,
    exclude: Option<&str>,
) -> Option<String> {
    let since = r.now().ok().map(|t| t.secs);
    for i in 0..FIND_TRIES {
        if i > 0 {
            let elapsed = match (since, r.now().ok()) {
                (Some(a), Some(b)) => b.secs - a,
                _ => 0,
            };
            if elapsed >= FIND_BUDGET_SECS {
                break;
            }
            r.sleep(FIND_WAIT);
        }
        if let Some(addr) = find_live_by_name(hc, m, name, exclude) {
            return Some(addr);
        }
    }
    None
}

/// `hc run` が落ちた後に、立った子を名前で探す回数・間・探し直す上限の秒。
const FIND_TRIES: u32 = 3;
const FIND_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
const FIND_BUDGET_SECS: i64 = 30;

/// 名前が `name` の生きた端末の住所を探す (ハブの core の一覧、無ければ子のマシンの一覧)。`hc run` が落ちたように見えても、
/// 子が立っていることがある (時間切れ・出力の読み違い)。住所が `exclude` の端末は飛ばす。
fn find_live_by_name(
    hc: &Hc<'_>,
    m: Option<&str>,
    name: &str,
    exclude: Option<&str>,
) -> Option<String> {
    let pick = |terms: &[Value], prefix: Option<&str>| -> Option<String> {
        terms
            .iter()
            .filter(|t| t["state"].as_str().is_none_or(|s| s == "live"))
            .filter(|t| t["name"].as_str() == Some(name))
            .filter_map(|t| t["address"].as_str())
            .map(|a| match prefix {
                Some(m) if !a.contains('/') => format!("{m}/{a}"),
                _ => a.to_owned(),
            })
            .find(|a| Some(a.as_str()) != exclude)
    };
    if let Some(addr) = hc.ls(false).ok().and_then(|t| pick(&t, None)) {
        return Some(addr);
    }
    let m = m?;
    let out = hc.exec(Some(m), None, 60, &["hc", "ls", "--json"]).ok()?;
    if !out.ok() {
        return None;
    }
    let v: Value = serde_json::from_str(out.stdout.trim()).ok()?;
    pick(v["terminals"].as_array()?, Some(m))
}

/// 端末の状態を 1 語で (`working`・`idle`・`blocked`・`報告なし`・`終わった`)。
fn status_word(term: &Value) -> String {
    if crate::hc::finished(term) {
        let code = term["exit_code"]
            .as_i64()
            .map_or("?".to_owned(), |c| c.to_string());
        return format!("終わった (終了コード {code})");
    }
    match crate::hc::state_of(term) {
        Some(s) => s.to_owned(),
        None => "報告なし".to_owned(),
    }
}

/// 子のマシンのパスを、子のマシンの HOME で `~` に縮める (表示用)。Unix (`/`) と Windows (`\`) の両方を読む。
fn short_remote(path: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return path.to_owned();
    }
    if path == home {
        return "~".to_owned();
    }
    match path.strip_prefix(home) {
        Some(rest) if rest.starts_with('/') || rest.starts_with('\\') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests;
