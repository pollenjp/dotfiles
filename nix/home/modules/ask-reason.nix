# ask-reason (自作の OSS。AI のコーディング エージェントが人に何かを求めるコマンド (UAC・ブラウザのサインインなど) を打つ直前に、理由の
# 窓を出す。pollenjp/ask-reason) を、使うマシン (dotfiles.askReason.enable。既定は all のグループの WSL) の PATH に入れ、Claude Code・
# Codex・agy の hook の登録に要る値を ~/.local/state/dotfiles/ask-reason.json に書く。中身は pkgs/ask-reason (GitHub の Release の静的な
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
# WSL でない Linux には窓が無い (ask-reason は呼び出しを記録するだけで、待つ規則のコマンドは止める)。既定は off で、ホストが true を
# 書けば入れて hook も登録する。
#
# hook (ask-reason hook claude|codex|agy) は、setup の bootstrap-claude-hook.sh・bootstrap-codex-hooks.sh・bootstrap-agy-hooks.sh が、
# ask-reason.json ({"enable": <bool>, "hook": {"enable": <bool>, "command": "<profile の bin の ask-reason>" | null}}。false でも必ず書く)
# の hook を読んで、足す・外す。command を profile の bin にするのは、世代を切り替えても変わらず、Codex が hook の中身で覚える信頼が
# 版上げで外れないため。Claude Code の PreToolUse は onFailure: block (hook が落ちる・時間切れならコマンドを止める) なので、ask-reason の
# 無いマシンに登録すると全部の shell のコマンドが止まる。入れるのと登録するのを、この switch 1 つで揃える。
#
# 表示の言語 (ASK_REASON_LANG) と規則のファイル (~/.config/ask-reason/rules.json。人が書き、ask-reason は書かない) は、dotfiles では
# 決めない (nix/README.md の「ask-reason」)。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles;
  enable = cfg.askReason.enable;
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

  # hook が起こす ask-reason (profile の bin。世代を切り替えても変わらない)
  hookCommand = "${config.home.profileDirectory}/bin/ask-reason";

  wrapped =
    pkgs.runCommand "ask-reason-dotfiles-${askReason.version}"
      {
        nativeBuildInputs = [ pkgs.makeWrapper ];
        inherit (askReason) meta;
        passthru = {
          unwrapped = askReason;
          inherit exePath;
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

  # 入れないマシンにも書く (setup の bootstrap-{claude-hook,codex-hooks,agy-hooks}.sh が、前に登録した hook を外すのに読む)
  home.file.".local/state/dotfiles/ask-reason.json".text =
    builtins.toJSON {
      inherit enable;
      hook = {
        inherit enable;
        command = if enable then hookCommand else null;
      };
    }
    + "\n";
}
