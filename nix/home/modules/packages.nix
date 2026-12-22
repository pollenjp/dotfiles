# グローバルに使う CLI ツール。
#
# 役割分担:
#   - グローバルな CLI ツール   -> Nix (このファイル)
#   - プロジェクト毎のツール固定 -> mise (mise.toml)
#   - 言語ランタイム (node/go)  -> mise (プロジェクト毎の切替が必要なため)
#   - python3                  -> Nix (modules/python.nix。プロジェクトで切り替えず、道具の前提として使うため)
{
  config,
  lib,
  pkgs,
  ...
}:

{
  # ntn だけは dotfiles.ntn.enable のホストに入れる (既定はグループ all だけ on)。並びは今までと同じ所に置く
  # (home.packages の順は home-path の derivation に入るので、ntn を入れるホストの世代を変えないため)。codex も同じく
  # dotfiles.codex.enable のホストにだけ入れる (末尾)
  home.packages =
    with pkgs;
    [
      ##########################################
      # mise から移管した CLI ツール
      ##########################################
      # cargo-binstall 経由でソースビルドされていたもの。
      # nixpkgs ではバイナリキャッシュから入るのでビルドが不要になる。
      bat
      eza
      fd # mise では cargo:fd-find
      procs
      ripgrep

      fzf
      # GitHub CLI (mise では github-cli)。Claude の git の credential helper
      # (dotfiles.claude.gitViaGh.enable、modules/claude.nix)・下の git gh・pjp-dev-tracker が使う。
      # programs.gh は使わない。~/.config/gh/config.yml を store に置くと gh 自身が
      # 書けなくなり、gitCredentialHelper は自分のターミナルの素の git まで gh に向けるため
      # (gh に向けるのは fetch 系の abbr / alias だけで、それは git gh が受け持つ)。
      gh
      ghq
      jq
      watchexec
      zellij

      # リソースモニタ。btop・htop・bottom (コマンド名は btm) を使い比べる。
      # programs.btop / programs.htop の settings は使わない。どちらも TUI の設定画面で
      # 変えた値を設定ファイルへ書き戻すが、settings を書くとそのファイルが store への
      # 読み取り専用の symlink になり、TUI での変更が残らなくなるため。
      btop
      htop
      bottom
      # htop の l (開いているファイルの一覧) が呼ぶ
      lsof

      # PR 全体の差分から変更ファイルを fzf で選び、選んだファイルだけの git diff を出す。
      # 実体は nix/pkgs/pjp-pr-diff/。fish の abbr と bash の alias の gdp で呼ぶ
      (callPackage ../../pkgs/pjp-pr-diff { })

      # GitHub との通信だけを gh の資格情報 (HTTPS) に向けて git を呼ぶ (git gh <コマンド>)。
      # 実体は nix/pkgs/git-gh/。fish の abbr と bash の alias の gfp-gh と、gitViaGh.enable のマシンの
      # fetch 系 (gf・gfp・gpul・gpull・gcl と git_* の関数) と setup の取得 (nix/scripts/ の git_github) が
      # 使う。option によらず入れる
      (callPackage ../../pkgs/git-gh { })

      # ghq の repo を org・repo 単位の木で選び、既定 branch を fetch と fast-forward で最新にする TUI (Rust)。
      # 実体は nix/pkgs/pjp-ghq-pull/。gitViaGh.enable のマシンでは fetch を上の git gh で打つ
      (callPackage ../../pkgs/pjp-ghq-pull { })

      # Notion の CLI (ntn)。nixpkgs に無いので、公式の配布物を版と sha256 で固定して入れる (実体は nix/pkgs/ntn/)。
      # pjp-dev-tracker など Notion へ書く skill が使う。`ntn update` では
      # 上がらない (store は書き換えられない)。版の上げ方は README の「ntn (Notion CLI) を Nix で入れる」。
      # 前に install script (curl) で入れた ntn が PATH で先に来ると、setup の bootstrap-path-shadow が警告する
    ]
    ++ lib.optional config.dotfiles.ntn.enable (callPackage ../../pkgs/ntn { })
    ++ [
      # 以下は対応する programs.* モジュールが入れるのでここには書かない:
      #   starship -> modules/starship.nix
      #   delta / git-lfs -> modules/git.nix
      #   fish -> modules/fish.nix
      #   mise -> modules/fish.nix (programs.mise)
      #   direnv / nix-direnv -> modules/direnv.nix
      #
      # .gitconfig が pager = delta を要求しているのに git-delta が
      # どの管理下にも無かった問題は modules/git.nix で解消している。

      ##########################################
      # これまでどの管理下にも無かった依存
      ##########################################
      tmux
      vim
      neovim
    ]
    # Codex CLI (OpenAI のコーディング エージェントの CLI) は dotfiles.codex.enable のホストに入れる (既定はグループ all だけ on)。nixpkgs の
    # codex ではなく、公式の GitHub の release の package を Windows と同じ版で入れる (実体は nix/pkgs/codex/。版と sha256 は Windows と
    # 共通の releases.json)。末尾に足すのは、入れないホストの home.packages の並び (home-path の derivation) を変えないため。Windows の
    # Codex CLI は Windows の runner の手順 codex (win/codex/Install-Codex.ps1)
    ++ lib.optional config.dotfiles.codex.enable (callPackage ../../pkgs/codex { })
    # GitLab の公式 CLI (glab) は dotfiles.glab.enable のホストに入れる (既定はグループ almost・all で on、minimum で off)。
    # programs.glab は使わず nixpkgs の pkgs.glab のみを入れる (~/.config/glab-cli/config.yml は glab auth login が書き換えるため、
    # programs.gh を使わないのと同じわけ)。末尾に足すのは、入れないホストの home.packages の並び (home-path の derivation) を変えないため。
    # Windows の GitLab CLI は Windows の runner の手順 glab (win/glab/Install-Glab.ps1)
    ++ lib.optional config.dotfiles.glab.enable pkgs.glab
    # Claude Code は dotfiles.claude.enable のホストに入れる (既定はグループ all だけ on)。前の mise の claude@latest でも nixpkgs の
    # claude-code でもなく、公式の GitHub の release の tar.gz を Windows と同じ版で入れる (実体は nix/pkgs/claude-code/。版と sha256 は
    # Windows と共通の releases.json。包みが Claude Code の自動更新を止める)。末尾に足すのは、入れないホストの home.packages の並び
    # (home-path の derivation) を変えないため。前に mise で入れた claude は bootstrap-mise.sh が [tools] から外す。Windows の Claude Code
    # は Windows の runner の手順 claude-code (win/claude-code/Install-ClaudeCode.ps1)
    ++ lib.optional config.dotfiles.claude.enable (callPackage ../../pkgs/claude-code { });
}
