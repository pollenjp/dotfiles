// pjp-prefix: 旧 herdr の prefix キー (Ctrl+K) を herdr-app で使う小窓。keys.json の global の Ctrl+K が mod.open:pjp-prefix で開き、
// 次の 1 キーで命令を流して閉じる (herdr-app の keys.json には、2 回に分けて打つキーの仕組みが無いので、mod の小窓で次のキーを待つ)。
//
// prefix の後のキー (旧 herdr の win/herdr/config.toml (外した。git の履歴にある) の [keys] と同じ):
//   Shift+C      worktree を作る。名前は hc/<形容詞>-<名詞>-<16 進 4 桁> (頭は旧 herdr の worktree/ とずらす。下の worktreeName) を自動で
//                付け、同じ名前の branch があれば作り直す。herdr-app の worktree の小窓に branch を渡すと、Enter を待たずに今の space の checkout の
//                HEAD から切り、新しい space を開く
//   Shift+G      同じく worktree を作り、新しい space の最初のタブで Claude Code を起動する (下の CLAUDE)
//   v |          右に分割 (pane.split right)          - Shift+S   下に分割 (pane.split down)
//   n p          次・前のタブ                          Shift+T ,   タブの名前を変える (名前を訊く)
//   c            新しいタブ (tab.new。Ctrl+Shift+T と同じく、開く前の space の focus のペインのフォルダで開く)
//   Tab o        今のタブの次のペイン                  g "         端末の picker (mod.open:picker)
//   Shift+O      次のエージェント (agent.next。旧 herdr の open_notification_target の代わり)
//   d            今の space の端末を全部止め、終わるのを待ってから space を閉じて worktree を消す。開く前の space で確かめの小窓 (自作の mod
//                pjp-worktree-remove) を開き、止める端末と警告を見せて Enter を待つ (branch は残す)。消す命令なので、一覧ではほかの行と並べず、
//                下に 1 行で分けて出す (BINDINGS の wide)。旧 herdr の d は detach だが、herdr-app には detach を割り当てない (窓を閉じても
//                端末が止まらない) ので、d をこの命令に使う。同じ確かめの小窓は、prefix なしの Ctrl+Q (keys.json の global) でも開く
//   Esc          取り消す。割り当てに無いキーは、何もせずに閉じる
//   Ctrl+K       (prefix のキーをもう 1 回) 開く前に focus があった端末へ Ctrl+K を送る (hc keys)。keys.json の section mod:pjp-prefix が、
//                小窓に focus がある間の Ctrl+K を pjp-prefix.literal (nextCommand の "literal") にする。無いと、global の Ctrl+K
//                (mod.open の 2 回目) が小窓を閉じるだけになる
//
// キーは打った文字 (key_char) で見る。日本語の配列でも " (Shift+2) と | (Shift+¥) はそのまま届く。一覧の行を押しても同じ命令を流す。
// 配る: dotfiles の runner の herdr-app-mods (この mod) と herdr-app-keys (keys.json に書き足す)。win/README.md の「herdr-app のキー」。

import { View, div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { run, props, closeOverlay, openOverlay, notify, theme, spaces, panes, focused, exec, hc, keys, nextCommand } from "herdr";

// worktree の名前に使う語 (hc/brave-cloud-7d08 の形)
const ADJECTIVES = [
  "amber", "bold", "brave", "bright", "brisk", "calm", "clear", "cool", "crisp", "deep", "eager", "fair",
  "fresh", "gentle", "glad", "golden", "grand", "green", "happy", "keen", "kind", "light", "lively", "lucky",
  "mellow", "mild", "misty", "neat", "noble", "proud", "quick", "quiet", "rapid", "sharp", "shiny", "silent",
  "silver", "smooth", "snowy", "soft", "solid", "steady", "sunny", "swift", "tidy", "warm", "wild", "wise",
];
const NOUNS = [
  "bay", "birch", "breeze", "brook", "canyon", "cedar", "cliff", "cloud", "coast", "creek", "dawn", "delta",
  "dune", "ember", "fern", "field", "forest", "frost", "glade", "grove", "harbor", "hill", "island", "lake",
  "leaf", "maple", "meadow", "mesa", "moon", "moss", "ocean", "peak", "pine", "pond", "rain", "reef",
  "ridge", "river", "shore", "sky", "snow", "spring", "star", "stone", "stream", "tide", "valley", "willow",
];
// 同じ名前の branch があったときに作り直す回数
const TRIES = 8;

// Shift+G で起動する Claude Code。c (agent-selector claude) で打ってすぐ Enter したときと同じ引数 (selector の既定。
// effort と model を明示し、Remote Control は付けない) で、画面を挟まずに直に claude を起こす (worktree を作った直後にすぐ使い始めるため)。
// argv が shell の abbr・alias・function を通るとは限らない (fish の abbr は打ったときだけ広がる) ので、中身を並べる。
// claude が PATH に無い machine では、herdr-app が端末のエラーを出し、shell が残る。
// selector の既定 (nix/pkgs/agent-selector/src/choice.rs の CLAUDE_DEFAULT_ARGS) と同じ引数・並びかは、runner の試験
// (win/runner/src/steps/herdr_app_keys.rs の claude_argv_matches_selector_default) が突き合わせる
const CLAUDE = ["claude", "--effort", "high", "--model", "claude-opus-5-5", "--dangerously-skip-permissions"];

const SPINNER = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
// 押しても次のキーとして読まないもの (修飾キーだけ)
const MODIFIERS = new Set(["shift", "control", "ctrl", "alt", "platform", "cmd", "super", "function", "fn", "capslock"]);

// 押すキー (打った文字。Shift+C は "C"。文字を打たないキーはその名前) → 命令。label は小窓の一覧に出す。wide の行は 2 列の一覧に入れず、その下に
// 1 行で出す (note は行の右に添える一言)
const BINDINGS = [
  { keys: ["C"], label: "worktree (名前は自動)", act: (p, cx) => p.worktree(cx, false) },
  { keys: ["G"], label: "worktree + Claude 起動", act: (p, cx) => p.worktree(cx, true) },
  { keys: ["v", "|"], label: "右に分割", act: (p) => p.runClosed("pane.split", { direction: "right", ...p.paneArg() }) },
  { keys: ["-", "S"], label: "下に分割", act: (p) => p.runClosed("pane.split", { direction: "down", ...p.paneArg() }) },
  { keys: ["n"], label: "次のタブ", act: (p) => p.runClosed("tab.next") },
  { keys: ["p"], label: "前のタブ", act: (p) => p.runClosed("tab.prev") },
  { keys: ["c"], label: "新しいタブ", act: (p) => p.runClosed("tab.new", p.spaceArg()) },
  { keys: ["T", ","], label: "タブの名前を変える", act: (p) => p.runClosed("tab.rename", p.origin.tab ? { id: p.origin.tab } : {}) },
  { keys: ["tab", "o"], label: "次のペイン", act: (p) => p.nextPane() },
  { keys: ["g", "\""], label: "端末を選ぶ (picker)", act: (p) => p.runClosed("mod.open", { name: "picker" }) },
  { keys: ["O"], label: "次のエージェント", act: (p) => p.runClosed("agent.next") },
  { keys: ["d"], label: "space の端末を閉じて worktree を消す", note: "確かめてから", wide: true, act: (p) => p.removeWorktree() },
];

const pick = (list) => list[Math.floor(Math.random() * list.length)];
const hex4 = () => Math.floor(Math.random() * 0x10000).toString(16).padStart(4, "0");
// worktree の名前。頭の hc/ (herdr-app と hc の世代の印) は、旧 herdr が付ける worktree/<形容詞>-<名詞>-<16 進 4 桁> とずらすため。同じ形だと、
// Windows のハブの worktree の branch が WSL の旧 herdr のハブのものと丸ごと重なりうる。重なると、両方のマシンの見回り役が同じハブのチケットを読む
// (win/README.md の「herdr-app のキー」)
const worktreeName = () => `hc/${pick(ADJECTIVES)}-${pick(NOUNS)}-${hex4()}`;

// 一覧に出すキーの名前 ("C" → "Shift+C"、"tab" → "Tab")
const keyLabel = (k) => (k === "tab" ? "Tab" : /^[A-Z]$/.test(k) ? `Shift+${k}` : k);
// keys.json の書き方のキー ("ctrl-k") を、人が読む形 ("Ctrl+K") と hc keys の形 ("ctrl+k") にする
const showKey = (k) => k.split("-").map((s) => (s.length === 1 ? s.toUpperCase() : s.charAt(0).toUpperCase() + s.slice(1))).join("+");
const hcKey = (k) => k.split("-").join("+");

// 押したキーを BINDINGS の名前にする: 打った文字か、文字を打たないキーの名前 ("tab"。Shift を足していれば "shift-tab")。
// Ctrl・Alt・Win を押していれば null (prefix の後のキーの組には無い)
function pressed(e) {
  const m = e.modifiers ?? {};
  if (m.control || m.alt || m.platform) return null;
  const ch = e.key_char;
  if (typeof ch === "string" && [...ch].length === 1 && ch.trim() !== "") return ch;
  const k = e.key ?? "";
  if ([...k].length === 1) return m.shift ? k.toUpperCase() : k;
  return m.shift ? `shift-${k}` : k;
}

export default class Prefix extends View {
  init(_props, cx) {
    // 開く前に focus があった所 (小窓を閉じた後の命令と、prefix のキーを送る先)
    const f = focused() ?? {};
    const pane = panes().find((p) => (f.pane ? p.pane === f.pane : p.focused));
    this.origin = {
      space: f.space ?? null,
      tab: f.tab ?? pane?.tab ?? null,
      pane: f.pane ?? pane?.pane ?? null,
      terminal: f.terminal ?? pane?.terminal ?? null,
      cwd: f.cwd ?? pane?.cwd ?? null,
    };
    // prefix のキーは keys.json で、この小窓を開くキー (無ければ ctrl-k)
    const opener = keys().find((b) => b.section === "global" && b.action === "mod.open:pjp-prefix")?.keys;
    this.prefix = typeof opener === "string" && opener ? opener : "ctrl-k";
    this.literal = keys().some((b) => b.section === "mod:pjp-prefix" && b.action === "pjp-prefix.literal");
    this.busy = false;
    this.closed = false;
    this.handle = cx.focus_handle();
    this.handle.focus();
    // 開いた直後に focus が端末へ戻ることがあるので、少し後にもう一度取る (herdr-app の picker・worktree の小窓と同じ)
    cx.timer.after(50, () => {
      if (!this.closed) this.handle.focus();
    });
    cx.spawn(async (cx) => {
      for (;;) {
        const c = await nextCommand();
        if (c === "literal" && !this.busy && !this.closed) this.sendPrefix(cx);
      }
    });
  }

  // この小窓を閉じる (閉じた後に命令を流す)
  dismiss() {
    if (this.closed) return;
    this.closed = true;
    closeOverlay(props().overlay);
  }

  // herdr-app が小窓を閉じたとき (Esc・外のクリック・mod.open の 2 回目) にも呼ばれる。名前を選んでいる途中なら、後から worktree の
  // 小窓を開かない
  async close() {
    this.closed = true;
  }

  // 小窓を閉じてから命令を流す (名前を訊く画面や picker を、この小窓の後ろでなく前に出す)
  runClosed(name, args) {
    this.dismiss();
    run(name, args ?? {});
  }

  paneArg() {
    return this.origin.pane ? { pane: this.origin.pane } : {};
  }

  // 新しいタブを開く space。フォルダは渡さない: herdr-app は space の focus のペインの今のフォルダで新しいタブを開き (Ctrl+Shift+T と同じ)、
  // そこで開けなければ machine の home で開き直す (フォルダを渡すと、開けないときに失敗する)
  spaceArg() {
    return this.origin.space ? { space: this.origin.space } : {};
  }

  // 今のタブの端末のペインを順に回す (最後の次は最初)
  nextPane() {
    this.dismiss();
    const list = panes().filter((p) => p.tab === this.origin.tab && p.terminal);
    if (list.length < 2) return;
    const at = list.findIndex((p) => p.pane === this.origin.pane);
    run("pane.focus", { pane: list[(at + 1) % list.length].pane });
  }

  // prefix のキーをもう 1 回: 開く前の端末へ prefix のキーを送る。1 つの小窓で 1 回だけ (押しっぱなしの繰り返しで、閉じ切る前に何度も
  // 届いても二重に送らない)。hc は呼んだ時点で走り出し、小窓を閉じても止まらない。結果を見る task は、閉じた後の task が打ち切られない
  // よう owner を null にし、小窓の cx を使わない
  sendPrefix(cx) {
    if (this.closed) return;
    const term = this.origin.terminal;
    if (term) {
      const sent = hc(["keys", term, hcKey(this.prefix)]);
      const title = `${showKey(this.prefix)} を ${term} へ送れなかった`;
      cx.spawn(
        async () => {
          try {
            const r = await sent;
            if (r.code !== 0) notify({ title, body: (r.stderr || r.stdout).trim(), level: "warning" });
          } catch (e) {
            notify({ title, body: String(e), level: "warning" });
          }
        },
        { owner: null },
      );
    }
    this.dismiss();
  }

  // 今の space の端末を止めて worktree を消す確かめの小窓 (自作の mod pjp-worktree-remove)。開く前の space を渡す (無ければ小窓が focus のある
  // space を使う)。止める・消すは小窓の側で、Enter を待ってから。window で開く: 外を押しても閉じず、Esc は mod に届くので、止めて消している間は
  // 閉じないでいられる (dialog は Esc を herdr-app が取って閉じ、閉じると小窓の仕事が打ち切られる)
  removeWorktree() {
    this.dismiss();
    openOverlay({ mod: "pjp-worktree-remove", kind: "window", width: 560, height: 440, props: this.spaceArg() });
  }

  // 名前を自動で付けた worktree。今の space の machine で、開く前のペインのフォルダの repo に同じ名前の branch が無いかを見てから、
  // herdr-app の worktree の小窓に渡す (git の repo でない・machine に届かないときは確かめずに渡し、小窓にわけを出させる)
  worktree(cx, withClaude) {
    if (this.busy || this.closed) return;
    this.busy = true;
    cx.notify();
    cx.spawn(async (cx) => {
      const on = spaces().find((s) => s.id === this.origin.space)?.machine ?? null;
      const folder = this.origin.cwd;
      let branch = null;
      for (let i = 0; i < TRIES && !branch; i++) {
        const name = worktreeName();
        let r = null;
        try {
          r = await exec("git", ["show-ref", "--verify", "--quiet", `refs/heads/${name}`], { ...(folder ? { cwd: folder } : {}), on, timeout: 15000 });
        } catch {}
        // 0: その名前の branch がある (作り直す)。1: 無い。ほか: 確かめられない
        if (!r || r.code !== 0) branch = name;
      }
      if (this.closed) return;
      this.dismiss();
      openOverlay({
        mod: "worktree",
        kind: "dialog",
        width: 460,
        height: 280,
        props: {
          space: this.origin.space,
          ...(folder ? { folder } : {}),
          action: "new",
          branch: branch ?? worktreeName(),
          ...(withClaude ? { argv: CLAUDE } : {}),
        },
      });
      // 閉じた小窓の cx は使わない (閉じると投げる)
    });
  }

  key(e, cx) {
    const k = e.key ?? "";
    if (MODIFIERS.has(k)) return;
    cx.stop_propagation();
    // 閉じた後 (閉じ切る前に届いたキー)・押しっぱなしの繰り返し・名前を選んでいる間のキーは読まない (Esc は herdr-app が閉じる)
    if (this.closed || e.is_held || this.busy) return;
    if (k === "escape") return this.dismiss();
    // prefix のキーをもう 1 回。キーの割り当ては on_key_down より先に効くので、ふつうはここに来ない (mod:pjp-prefix があれば nextCommand の
    // literal、無ければ global の mod.open の 2 回目が小窓を閉じる)。global に小窓を開くキーが無いとき (palette から開いたなど) の受け口
    if (e.keystroke === this.prefix) return this.sendPrefix(cx);
    const name = pressed(e);
    const b = name && BINDINGS.find((x) => x.keys.includes(name));
    if (!b) return this.dismiss();
    b.act(this, cx);
  }

  render(cx) {
    const t = theme();
    const chip = (k) =>
      div().px(5).py(1).rounded(4).border_1().border_color(t.border).bg(t.raised).text_size(11.5).text_color(t.foreground).child(keyLabel(k));
    const row = (b, i) =>
      h_flex()
        .id(`pp-${i}`)
        .h(24)
        .px(4)
        .gap(8)
        .items_center()
        .rounded(5)
        .cursor_pointer()
        .hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => {
          if (!this.busy && !this.closed) b.act(this, cx);
        })
        .child(h_flex().w(104).flex_none().gap(4).children(b.keys.map(chip)))
        .child(div().flex_1().min_w(0).truncate().text_color(t.muted).child(b.label))
        .when(Boolean(b.note), (el) => el.child(div().flex_none().text_size(11).text_color(t.dim).child(b.note)));
    // 2 列に並べる行と、その下に 1 行で出す行 (wide)。行の id は BINDINGS の中の位置
    const grid = BINDINGS.filter((b) => !b.wide);
    const wide = BINDINGS.filter((b) => b.wide);
    const half = Math.ceil(grid.length / 2);
    const col = (list) => v_flex().flex_1().min_w(0).gap(2).children(list.map((b) => row(b, BINDINGS.indexOf(b))));
    const prefix = showKey(this.prefix);
    return v_flex()
      .id("pjp-prefix")
      .track_focus(this.handle)
      .on_key_down((e, cx) => this.key(e, cx))
      .size_full()
      .p(14)
      .gap(10)
      .bg(t.popover)
      .text_size(13)
      .child(
        h_flex()
          .items_center()
          .gap(8)
          .child(div().px(6).py(1).rounded(5).bg(t.accent).text_color(t.accent_foreground).font_semibold().child(prefix))
          .child(div().flex_1().font_semibold().text_color(t.foreground).child(this.busy ? "worktree の名前を選んでいます…" : "次のキーを押す"))
          .child(div().text_size(11).text_color(t.dim).child("Esc で取り消す")),
      )
      .child(
        this.busy
          ? h_flex().gap(8).items_center().text_color(t.muted).child(div().frames(SPINNER, 90)).child("同じ名前の branch が無いかを見ています")
          : v_flex()
              .gap(10)
              .child(h_flex().gap(16).child(col(grid.slice(0, half))).child(col(grid.slice(half))))
              .children(wide.map((b) => row(b, BINDINGS.indexOf(b)))),
      )
      .when(this.literal && !this.busy, (el) => el.child(div().text_size(11).text_color(t.dim).child(`${prefix} をもう一度: 開く前の端末へ ${prefix} を送る`)));
  }
}
