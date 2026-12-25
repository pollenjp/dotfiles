# bash / fish のどちらからも使う、シェル非依存の設定。
#
# 複製元: shell/000_constant.sh / shell/050_common.sh / shell/260_env_vars.sh
#         (および .fish/ 側の同名ファイル)
{ config, lib, ... }:

{
  home.sessionVariables = {
    SUDO_EDITOR = "vim";
    BASE_PATH_TO_WORK = "${config.home.homeDirectory}/workdir";
    BASE_PATH_TO_GITHUB_COM = "${config.home.homeDirectory}/workdir/github.com";
  };

  # 複製元: 050_common の PATH 前置
  # (bash 版は case 文での重複チェック、fish 版は fish_add_path --prepend)
  #
  # ~/.cargo/bin は、agent-skills-private の clone を持つホスト (dotfiles.privateSkills.enable) だけ前に足す。そこへ
  # bootstrap-pjp.sh が claude-skills の shim を pjp-skills の名前で入れ、bootstrap-mise.sh が mise の rust で rustup (cargo・rustc の
  # proxy) を入れる。入口の pjp は公開の道具 (modules/pjp-tools.nix。Nix の profile) で、ここより後ろにあるので、bootstrap-pjp.sh は
  # 前の手順が ~/.cargo/bin に入れた shim の pjp を外す (dotfiles-private の ADR 124)。対話の bash は ~/.cargo/env (bash.nix の initExtra) でも足すが、~/.bashrc は対話でないと先頭で返るので、
  # login のシェル (hc の core が読む login の環境。下の mise の shim の節) には入らなかった。
  home.sessionPath = [
    "$HOME/bin"
    "$HOME/.local/bin"
  ]
  ++ lib.optional config.dotfiles.privateSkills.enable "$HOME/.cargo/bin";

  # mise の shim (~/.local/share/mise/shims) を、herdr-core を入れるホスト (dotfiles.herdrCore.enable) の login の環境の
  # PATH の最後に足す。
  #
  # hc 0.1.21 は、SSH で立った Linux の core に、アカウントの shell の非対話の login 環境を 1 回読ませ、hc の子 (端末と hc exec の
  # コマンド) をその env で起こす (hc --skill の「A new Linux core started over SSH loads the account shell's non-interactive login
  # environment once」)。--via の machine は、--via のコマンドが login のシェルなら同じになる (Windows の hc が
  # wsl.exe -d example-wsl --cd ~ -e bash -lc でつなぐ example-wsl の形。hc の手引きの例の `-e sh -c` で足した machine は login の環境を読まない)。
  # 下の mise activate は対話のシェルだけで効く (home-manager は ~/.bashrc の対話の部分と config.fish の is-interactive に置く) ので、
  # mise で入れる道具 (bootstrap-mise.sh の agy など。前は claude も) が hc の子から名前で引けなかった。shim なら、版を上げても dir が変わらず、cwd の
  # mise.toml の版も選ぶ。
  #
  # 前ではなく最後に足すのは、project で mise に入れた道具の shim が、Nix の同じ名前の道具を隠さないため (mise の shim は、
  # cwd に版の無い道具を PATH の shim の置き場の外の同じ名前の実行ファイルへ渡す (設定 not_found_system_fallback の既定) が、
  # 先に来ると mise を通ってから渡る: 信頼していない mise.toml のある dir では確認で止まり、渡った先が shim を選び直すと回る)。
  # 対話のシェルでは mise activate が install の場所を前に足すので、今までどおり mise の版が先に来る (mise activate は shim の
  # 置き場も PATH の頭へ置き直す。設定 activate_shims と not_found_auto_install の既定。ここで最後に足した並びは、対話の
  # シェルには残らない)。
  #
  # sessionPath ではなく sessionVariablesExtra に書くのは、sessionPath が前に足す形しか持たないため。hm-session-vars.sh の
  # 最後に置かれ、fish には home-manager が babelfish で写す (tests/login-path.nix が bash と fish で読んで確かめる)。
  home.sessionVariablesExtra = lib.mkIf config.dotfiles.herdrCore.enable ''
    export PATH="$PATH''${PATH:+:}''${MISE_DATA_DIR:-''${XDG_DATA_HOME:-$HOME/.local/share}/mise}/shims"
  '';

  # 複製元: .bash/03_mise.sh の `mise activate bash` と
  #         .fish/060_mise.fish の `mise activate fish`
  #
  # NOTE: globalConfig を設定しないので ~/.config/mise/config.toml は
  #       home-manager が生成しない。言語ランタイムの管理は mise 自身に任せる。
  #
  # NOTE: .bash/03_mise.sh は起動のたびに
  #       ~/.local/share/bash-completion/completions/mise を書き出していたが、
  #       補完は mise パッケージ同梱のものが使われるので不要になった。
  programs.mise = {
    enable = true;
    enableBashIntegration = true;
    enableFishIntegration = true;
  };
}
