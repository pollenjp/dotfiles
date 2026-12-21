# ask-reason (自作の OSS。AI のコーディング エージェントが人に何かを求めるコマンド (UAC・ブラウザのサインインなど) を打つ直前に、理由の
# 窓を出す。pollenjp/ask-reason) を、使う WSL (dotfiles.askReason.enable。既定は all のグループの WSL) の PATH に入れ、Claude Code・
# Codex・agy の hook の入口を置き、hook の登録に要る値を ~/.local/state/dotfiles/ask-reason.json に書く。中身は pkgs/ask-reason (GitHub の Release の静的な
# 実行ファイルを版と SHA-256 で固定したもの)。使い方と決まりは nix/README.md の「ask-reason」、ask-reason の細部はその README
# (`ask-reason --skill` は AI エージェント向けの手引き)。
#
# WSL の ask-reason は規則を読み、hook に答え、記録を書き、窓は Windows の ask-reason.exe に出させる。Windows の側は Windows の runner
# (dotfiles apply の手順 ask-reason。ホストの値の [tools] windowsAskReason) が win/ask-reason/Install-AskReason.ps1 で同じ版を入れる。
# 包みは既定の環境変数を 1 つ足す (--set-default なので、環境に値があればそちらが勝つ):
#
#   ASK_REASON_EXE   Windows の ask-reason.exe の WSL のパス。Install-AskReason.ps1 の既定の置き場所 (%LOCALAPPDATA%\Programs\ask-reason)
#                    を、dotfiles.wsl.windowsUserName (無ければ wsl.onePassword.windowsUserName) で組み立てる。Windows の PATH に頼らず、
#                    WSL が Windows の PATH を読み直す (wsl --shutdown) のも待たない。WSL でない・Windows のユーザー名が無ければ足さない
#                    (ask-reason は Windows の PATH から探す)。ask-reason はこの値の所にファイルが無いと PATH を探さないので、別の所に
#                    入れたら環境の ASK_REASON_EXE で向ける
#
# home.sessionVariables にしないのは、ログインし直すまで今の shell に入らず、Claude Code が起こす hook にも届かないため (op-reason と同じ)。
#
# WSL でない Linux には窓が無い (ask-reason は呼び出しを記録するだけで、待つ規則のコマンドは止める)。ホストが true を書いても入れない
# (道具の表 lib/groups.nix の env が wsl なので、ホストの要約も「効かない」と出す)。
#
# ~/.local/state/dotfiles/ask-reason.json ({"enable": <bool>, "hook": {"enable": <bool>, "command": "<hook の入口>"}}) は、このマシンで
# hook (ask-reason hook claude|codex|agy) を Claude Code・Codex・agy に登録するか (hook.enable) と、dotfiles が置く hook の command
# (hook.command。on/off によらず書く)。setup がこれに従って hook を足す・外す。off のマシンで外すのは command がこの値の hook だけで、
# 手で登録した hook は残る。
#
# hook の command は、世代に属さない入口 (~/.local/share/dotfiles/hooks/ask-reason。下の activation が置き、off にしても消さない) にする。
# 入口は profile の bin の ask-reason があればそれに替わり、無ければ hook の入力を読み捨てて何も答えずに 0 で終わる (hook が無いのと同じ)。
# Claude Code の PreToolUse は onFailure: block (hook が落ちる・時間切れならコマンドを止める) なので、profile の bin を直に登録すると、
# switch で外す・前の世代に戻す・setup が hook を外す手順の前で落ちる、のどれでも ask-reason が消えて hook が残り、全部の shell の
# コマンドが止まる。入口の置き場所と中身は世代を切り替えても変わらず、Codex が hook の中身で覚える信頼も版上げで外れない。
#
# 表示の言語 (ASK_REASON_LANG) は、dotfiles では決めない (nix/README.md の「ask-reason」)。
# 規則のファイル ~/.config/ask-reason/rules.json (files/ask-reason/rules.json。ask-reason は読むだけで書かない) は、ask-reason を入れる
# マシンに置く。Windows には同じファイルを win/manifest.toml (base = "nix") が %LOCALAPPDATA%\ask-reason\rules.json へ配る。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles;
  # 窓は Windows の ask-reason.exe が出すので、入れるのは WSL だけ
  enable = cfg.askReason.enable && cfg.wsl.enable;
  askReason = pkgs.callPackage ../../pkgs/ask-reason { };

  windowsUserName =
    if cfg.wsl.windowsUserName != null then
      cfg.wsl.windowsUserName
    else
      cfg.wsl.onePassword.windowsUserName;
  # win/ask-reason/Install-AskReason.ps1 の -InstallDir の既定 (%LOCALAPPDATA%\Programs\ask-reason) の ask-reason.exe
  # dotfiles-ref.LINT.IfChange(install-dir)
  exePath =
    if !cfg.wsl.enable || windowsUserName == null then
      null
    else
      "/mnt/c/Users/${windowsUserName}/AppData/Local/Programs/ask-reason/ask-reason.exe";
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/ask_reason_hook.rs:install-dir, win/ask-reason/Install-AskReason.ps1:install-dir)

  # hook の入口 (世代に属さない。下の activation が置く) と、入口が替わる ask-reason (profile の bin。世代を切り替えても変わらない)
  hookEntry = "${config.home.homeDirectory}/.local/share/dotfiles/hooks/ask-reason";
  hookTarget = "${config.home.profileDirectory}/bin/ask-reason";
  # 入口の中身。/bin/sh と shell の組み込みだけで動く (store のものに頼ると、世代を戻して GC した後に起きない)。hook (hook <agent>) の
  # ときだけ入力を読み捨てる (手で --version などを打ったときに待たない)
  mkHookEntry =
    target:
    pkgs.writeTextFile {
      name = "ask-reason-hook-entry";
      executable = true;
      text = ''
        #!/bin/sh
        # ask-reason の hook の入口 (dotfiles の nix/home/modules/ask-reason.nix が置く。home-manager の世代には属さない)。
        # ask-reason があればそれに替わる。無ければ (switch で外した・前の世代に戻した) 何も答えずに 0 で終わる (hook が無いのと同じ)
        exe=${lib.escapeShellArg target}
        if [ -x "$exe" ]; then
          exec "$exe" "$@"
        fi
        if [ "$1" = hook ]; then
          while IFS= read -r line; do :; done
        fi
        exit 0
      '';
    };
  hookEntryFile = mkHookEntry hookTarget;

  wrapped =
    pkgs.runCommand "ask-reason-dotfiles-${askReason.version}"
      {
        nativeBuildInputs = [ pkgs.makeWrapper ];
        inherit (askReason) meta;
        passthru = {
          unwrapped = askReason;
          inherit exePath mkHookEntry hookEntryFile;
        };
      }
      ''
        mkdir -p "$out/bin"
        makeWrapper ${askReason}/bin/ask-reason "$out/bin/ask-reason" ${
          lib.optionalString (exePath != null) "--set-default ASK_REASON_EXE ${lib.escapeShellArg exePath}"
        }
      '';
in
{
  home.packages = lib.optional enable wrapped;

  # 追加の規則 (Playwright Extension 接続許可の 2 段階承認など)。ask-reason を入れるマシンに置く (ask-reason は読むだけで書かない)
  xdg.configFile = lib.mkIf enable {
    "ask-reason/rules.json".source = ../../files/ask-reason/rules.json;
  };

  # hook の入口を置く (中身が同じなら何もしない)。動いている hook が読みかけの入口を起こさないよう、同じ dir の一時の名前に書いてから
  # mv する。off にしても消さない (登録が外れる前に入口が消えると、hook が残ったまま起きない)
  home.activation.askReasonHookEntry = lib.mkIf enable (
    lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      ask_entry=${lib.escapeShellArg hookEntry}
      if [[ ! -x $ask_entry || $(cat "$ask_entry" 2>/dev/null) != "$(cat ${hookEntryFile})" ]]; then
        run mkdir -p "''${ask_entry%/*}"
        run install -m 755 ${hookEntryFile} "$ask_entry.tmp-$$"
        run mv -f "$ask_entry.tmp-$$" "$ask_entry"
        echo "ask-reason: hook の入口を $ask_entry に置いた"
      fi
    ''
  );

  # 入れないマシンにも書く (前に登録した hook を外すには、off と分かる値と、外す hook の command が要る)
  home.file.".local/state/dotfiles/ask-reason.json".text =
    builtins.toJSON {
      inherit enable;
      hook = {
        inherit enable;
        command = hookEntry;
      };
    }
    + "\n";
}
