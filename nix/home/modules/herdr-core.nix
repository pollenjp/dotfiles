# herdr-core (hc) を Linux のホストに入れる (dotfiles.herdrCore.enable。既定は Linux なら true)。
#
# herdr-app が SSH でつなぐ machine は、その machine の herdr-core が terminal を持つ。手元の core は SSH で remote の
# `herdr-core connect` を起動し、remote は非対話の sh で `p=$(command -v herdr-core) || p=$HOME/.local/bin/herdr-core` を
# 探す (herdr-core の machines.rs)。無いか古いと、herdr-app・`hc machine add --install`・`hc machine update` が
# ~/.local/bin/herdr-core に写す (hc が無ければ hc の symlink も)。
#
# - 版は Windows の herdr-core と同じ (nix/pkgs/herdr-core/releases.json)。同じ版なら写し直しを聞かれずにつながる
# - package の bin/herdr-core と hc は、core を立てたシェルに固有の env (旧 herdr の pane の HERDR_ENV など・mise の全体の rust の
#   RUSTUP_TOOLCHAIN) を外してから本物 (libexec/) を起こす包み (pkgs/herdr-core/default.nix の「立てたシェルに固有の env を外す包み」)。
#   どこから core が立っても、hc の子に漏れない
# - home.packages に入れる (対話のシェルの herdr-core と hc)
# - ~/.local/bin/herdr-core と hc も、同じ binary へのリンクにする。非対話の SSH の PATH に nix の profile が入らない形のホスト
#   (single-user の Nix は ~/.profile にしか足さず、home-manager の ~/.bashrc は先頭で非対話を返す) でも、remote の探し先の
#   2 つ目で見つかるように。multi-user の Nix の Ubuntu (この形の WSL) は、installer が /etc/bash.bashrc の先頭に足した行を
#   SSH の bash が読むので、1 つ目 (command -v) で profile のものが見つかる
# - 前に `hc machine add --install` などで写した ~/.local/bin/herdr-core・hc は、リンクに置き換える (force と、リンクの前に消す
#   activation)。古い写しが残ると、PATH で ~/.local/bin が nix の profile より先に来て (home.sessionPath)、対話の hc が古い版になる。
#   home-manager は、置き先がふつうのファイルで中身が同じなら (同じ版を写したもの) force でも置き換えないので、linkGeneration の前に
#   消す。残すと store の外の書けるファイルになり、そこから打つ hc update は nix のものとして断られず、Linux には取得元のフィードが
#   無いので公式の最新へ上がる
# - store の core は `hc update` が「nix のもの」として断る (実行ファイルの実体が /nix/store/ の下)。dotfiles が入れたホストへは
#   `hc machine update` を打たない (~/.local/bin/herdr-core を落とした binary に置き換え、次の switch でリンクに戻る)。版は
#   releases.json を上げる PR で、Windows と一緒に上げる
# - server は user の service (hc-serve-<id>.service) で、systemd の linger が無いとログアウトで user manager ごと止まる。linger は
#   この module ではなく setup の手順 linger が有効にする (dotfiles.linger.enable。既定はこの option と同じ。nix/README.md の
#   「ログアウトしても止めない (linger)」)
# - dotfiles.agents.gitViaGh.enable なら、package の包みが GitHub を gh の資格情報 (HTTPS) で通す組 (lib/git-via-gh.nix) を core の env に
#   足す (pkgs/herdr-core/default.nix の「GitHub を gh の資格情報 (HTTPS) で通す組」)。hc exec・hc run の子は Claude の会話の env でなく
#   core の env で起きるので、ハブが hc exec で打つ素の git fetch が SSH (1Password の確認の窓) に出ていた。効くのは core が次に立った時から
#   (nix/README.md の「hc の core の env と hc の子の PATH」)
#   - hc 0.1.23 から、暗黙に起きる core (hc ls・hc run・herdr-core connect など) は呼んだ process の env を捨てて login の環境を
#     取り込むので、包みの組が届かない。gitViaGh.enable なら、~/.profile (bash・sh の login) と config.fish の login の初期化に、hc の
#     取り込みの shell (HC_LOGIN_CAPTURE がある) のときだけ同じ組を足す行を置く (pkgs/herdr-core/default.nix の「hc が login の環境を
#     取り込むときの組」)。ほかの login のシェル・cron・ほかの道具の git には足さない
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles.herdrCore;
  prAssignee = config.dotfiles.agents.prAssignee;
  herdrCore = pkgs.callPackage ../../pkgs/herdr-core {
    gitConfig = lib.optionals config.dotfiles.agents.gitViaGh.enable (import ../../lib/git-via-gh.nix);
    inherit prAssignee;
  };
  bin = "${herdrCore}/bin/herdr-core";
  # hc が login の環境を取り込むときに組を出す script (gitViaGh.enable のときだけ package にある)
  loginGitConfig = "${herdrCore}/libexec/herdr-core/login-git-config";
  hasLoginEnv = config.dotfiles.agents.gitViaGh.enable || prAssignee != null;
in
{
  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = pkgs.stdenv.hostPlatform.isLinux;
        message = "dotfiles.herdrCore.enable は Linux のホストだけ (herdr-core の公式の Linux 版を入れる。macOS は herdr-app が入れる)";
      }
    ];

    home.packages = [ herdrCore ];

    # hc の login の取り込みのときだけ gitViaGh の組・PJP_PR_ASSIGNEE を足す (冒頭のコメント)。HC_LOGIN_CAPTURE は hc が取り込みの shell にだけ渡す
    programs.bash.profileExtra = lib.mkIf hasLoginEnv (
      ''
        if [ -n "''${HC_LOGIN_CAPTURE-}" ]; then
      ''
      + lib.optionalString config.dotfiles.agents.gitViaGh.enable ''
        eval "$(${loginGitConfig} sh)"
      ''
      + lib.optionalString (prAssignee != null) ''
        export PJP_PR_ASSIGNEE=${lib.escapeShellArg prAssignee}
      ''
      + ''
        fi
      ''
    );
    programs.fish.loginShellInit = lib.mkIf hasLoginEnv (
      ''
        if set -q HC_LOGIN_CAPTURE
      ''
      + lib.optionalString config.dotfiles.agents.gitViaGh.enable ''
        ${loginGitConfig} fish | source
      ''
      + lib.optionalString (prAssignee != null) ''
        set -gx PJP_PR_ASSIGNEE ${lib.escapeShellArg prAssignee}
      ''
      + ''
        end
      ''
    );

    home.file.".local/bin/herdr-core" = {
      source = bin;
      force = true;
    };
    home.file.".local/bin/hc" = {
      source = bin;
      force = true;
    };

    # 前に写した ~/.local/bin/herdr-core・hc (ふつうのファイル) を、リンクを張る前に消す (上の冒頭のコメント)
    home.activation.herdrCoreLinks = lib.hm.dag.entryBetween [ "linkGeneration" ] [ "writeBoundary" ] ''
      for f in "$HOME/.local/bin/herdr-core" "$HOME/.local/bin/hc"; do
        if [[ -e $f && ! -L $f ]]; then
          verboseEcho "herdr-core: 前に写した $f を消す (nix のものへのリンクにする)"
          run rm -f "$f"
        fi
      done
    '';
  };
}
