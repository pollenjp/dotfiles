# fish shell。
#
# 複製元: .config/fish/config.fish と .fish/*.fish (17 ファイル / 610 行)
#
# レガシー側は 000_ / 050_ / 2XX_ という数字プレフィックスで読み込み順を制御して
# いたが、Nix では役割別に整理し直している。順序が本質的に効くもの
# (PATH の前置、mise activate、starship init) だけを interactiveShellInit の
# 並び順で表現する。
#
# ## 平坦化で判明した重複 (レガシーでは後勝ちだった)
#
#   f  : 201_git の 'git fetch' を 250_alias の 'cd ..' が上書き -> 'cd ..' を採用
#   ls : 060_mise の 'eza' を 250_alias の 'eza --group-directories-first -F' が
#        上書き -> 後者を採用
#
# ## 移植しなかったもの
#
#   010_fish_fisher : fisher 自体が programs.fish.plugins で不要になる
#   252 の日次 pin  : flake.lock が担うので不要
{
  config,
  lib,
  pkgs,
  ...
}:

let
  # fetch 系 (GitHub から読むだけのコマンド) の abbr と function が打つ git。
  # dotfiles.claude.gitViaGh.enable なら、GitHub との通信を gh の資格情報 (HTTPS) に向ける
  # git gh (nix/pkgs/git-gh)。push 系 (gp・gpf・gpup) は含めず、今までどおり git (ssh) で打つ。
  # bash.nix の同じ let とそろえる。
  gitFetch = if config.dotfiles.claude.gitViaGh.enable then "git gh" else "git";

  # gfp の中身。gfp-base は今までの gfp、gfp-gh は git gh で同じことをし、gfp は上の gitFetch で選ぶ
  # (gitViaGh.enable なら gfp-gh と、でなければ gfp-base と同じ中身)。fish の abbr は展開した結果を
  # もう一度は展開しないので、gfp には gfp-gh / gfp-base の名前ではなく中身を書く。
  gfpWith = git: "${git} fetch --prune && ${git} pull";
in
{
  # 000_constant / 050_common / 260_env_vars / 060_mise のシェル非依存部分は
  # modules/shell-common.nix にある (bash と共有)。

  # 複製元: 298_starship
  # -> programs.starship.enableFishIntegration = true (modules/starship.nix)

  programs.fish = {
    enable = true;

    # 複製元: .config/fish/fish_plugins + 010_fish_fisher.fish
    #
    # fisher (curl でインストーラ取得 + 日次 update) が丸ごと不要になる。
    # fisher 自身もプラグイン一覧に入っていたが、Nix 管理では不要。
    plugins = [
      {
        name = "autopair";
        src = pkgs.fishPlugins.autopair.src;
      }
      {
        name = "fzf-fish";
        src = pkgs.fishPlugins.fzf-fish.src;
      }
    ];

    shellAbbrs = {
      #########################
      # 複製元: 250_alias
      #########################
      f = "cd ..";
      ff = "cd ../..";
      fff = "cd ../../..";
      ffff = "cd ../../../..";
      # e は bash (bash.nix の shellAliases) と Windows の PowerShell
      # (win/powershell/dotfiles.ps1 の function と略語の表) にも置いている。直すときは 3 つをそろえる。
      e = "exit";
      H = "head";
      show_ports_netstat = "netstat -tulpn";
      show_ports_ss = "ss -ltnp";
      today = "date '+%Y-%m-%d'";
      ep = "echo-PATH";
      ws = "touch-vscode-workspace (basename (pwd))";
      cp = "cp -i";
      mv = "mv -i";
      vi = "vim";
      LESS = "less -imMSR";
      ls = "eza --group-directories-first -F";
      la = "eza --group-directories-first -F -a";
      ll = "eza --group-directories-first -F -a -l --header";
      l = "eza --group-directories-first -F -a -1";
      ssh-agent-start = "exec ssh-agent $SHELL";

      #########################
      # 複製元: 060_mise の代替コマンド
      #########################
      cat = "bat";
      grep = "rg";
      fuz = "fzf";

      #########################
      # 複製元: 201_git
      #########################
      # fetch 系 (gcl・gf・gfp・gpul・gpull) は gitFetch で打つ (上の let)。gfp-base / gfp-gh は
      # option によらず ssh / gh の経路を選んで打つためのもの。
      g = "git";
      ga = "git add";
      gap = "git add -p";
      gb = "git branch";
      gc = "git commit -v";
      gca = "git commit -v -a";
      gcam = "git commit -v --amend";
      gcl = "${gitFetch} clone --recurse-submodules";
      gcm = "git commit -m";
      gcp = "git commit -p -v";
      gcpm = "git commit -p -m";
      gf = "${gitFetch} fetch --prune";
      gfp = gfpWith gitFetch;
      gfp-base = gfpWith "git";
      gfp-gh = gfpWith "git gh";
      gl = "git log";
      glo = "git log --oneline --decorate";
      glog = "git log --graph --decorate --pretty=format:'%C(auto)%h %C(cyan)%ad%C(auto) %d %s' --date=iso --color=always";
      gloga = "git log --graph --decorate --pretty=format:'%C(auto)%h %C(cyan)%ad%C(auto) %d %s' --date=iso --color=always --all";
      glf = "git log --format='%C(auto)%h%Creset %G? %s'";
      glfg = "git log --format='%C(auto)%h%Creset %G? %s' --graph";
      glfga = "git log --format='%C(auto)%h%Creset %G? %s' --graph --all";
      gls = "git log --stat";
      glsp = "git log --stat -p";
      gm = "git merge";
      gop = "git checkout -p";
      gp = "git push";
      gpf = "git push --force-with-lease";
      gpup = "git_push_set_upstream";
      gpul = "${gitFetch} pull";
      gpull = "${gitFetch} pull";
      gds = "git diff --staged";
      gg = "git grep";
      gr = "git restore";
      grhh = "git reset --hard";
      grs = "git reset --soft";
      gs = "git status";
      gst = "git stash --include-untracked";
      gstp = "git stash pop";
      gwip = "git_commit_WIP";
      gpr = "git_fetch_pull_request";
      w = "git switch";
      gw = "git switch";

      #########################
      # PR の差分を見る
      #########################
      # PR 全体の差分から変更ファイルを fzf で選び、選んだファイルだけの git diff を出す
      # (nix/pkgs/pjp-pr-diff)。gds (git diff --staged) と同じ並びで、p は PR の p。
      # 同じ名前を bash (bash.nix の shellAliases) にも置いている。直すときは 2 つをそろえる。
      gdp = "pjp-pr-diff";

      #########################
      # 複製元: 251_alias_k8s
      #########################
      k = "kubectl";
      ksysex = "kubectl --namespace=kube-system exec -i -t";

      #########################
      # 複製元: 252_alias_mise
      #########################
      m = "mise";
      mr = "mise run";
      # settings.minimum_release_age (bootstrap-mise.sh が dotfiles.mise の値 (既定 9d) を入れる) を、この 1 回の
      # 実行だけ 0d / 1d にする。公開 9 日未満の版が要るときの逃げ道
      # (`mise0 use -g claude@latest` など。bootstrap-mise.sh も claude は mise1 と同じ
      # 1d で入れる)。config.toml は書き換えないので、次の素の `mise` では遅延が効いたまま。
      mise_with_no_release_age = "MISE_MINIMUM_RELEASE_AGE=0d mise";
      mise_with_one_release_age = "MISE_MINIMUM_RELEASE_AGE=1d mise";
      # 上の 2 つの短縮形。fish の abbr は展開した結果をもう一度は展開しないので、
      # 長い名前を指さずに中身をそのまま書く (bash.nix / fish.nix で揃える)。
      mise0 = "MISE_MINIMUM_RELEASE_AGE=0d mise";
      mise1 = "MISE_MINIMUM_RELEASE_AGE=1d mise";

      #########################
      # 複製元: 253_alias_terminal_mux
      #########################
      ta = "tmux a -t";
      td = "tmux detach -s";
      tkill-sess = "tmux kill-session";
      tls = "tmux ls";
      tls-panes = "tmux list-panes";
      tchdir = "tmux-cwd";

      schdir = ''screen -X eval "chdir $PWD"'';
      slayout = ''screen -X eval "layout save default"'';
      sss = "screen -S";
      sls = "screen -ls";
      sa = "screen -r";
      sd = "screen -d";
      skill-sess = "screen-kill-session";

      zls = "zellij list-sessions";
      za = "zellij attach";
      zkill = "zellij kill-session";
      zkill-all = "zellij kill-all-sessions";
      zdel = "zellij delete-session";
      zdel-all = "zellij delete-all-sessions";

    }
    # herdr を入れるホスト (dotfiles.herdr.enable。既定はグループで決まり、all で on) だけに置く
    // lib.optionalAttrs config.dotfiles.herdr.enable {
      # herdr。zellij の z* と指の動きが揃うよう、先頭の z を h に変えただけ。
      # キーバインドを揃えたのと同じ方針 (files/herdr/config.toml)。
      #
      #   z -> h    zss -> hss    zls -> hls    za -> ha    zkill -> hkill    zdel -> hdel
      #
      # zellij の `z` は SHELL を差し替えるための function だが、herdr では
      # config.toml の default_shell = "fish" が同じ役目を果たすのでラップする
      # ものが無い。`h` は素の abbr で足りる。以下も `h` ではなく `herdr` を
      # 直に呼んでいるので、`h` を消しても残りは動く。
      #
      # 名前の衝突は PATH 上の `h` で始まる短いコマンドと、bash / fish の実環境の
      # alias / abbr / function / builtin の両方で確認済み。下記はすべて空いていた。
      # **`hd` だけは埋まっている** (`/usr/bin/hd` = hexdump)。sd / td にあたる
      # detach の枠だが、herdr の detach は prefix+d のキーバインドだけで CLI に
      # 無いので、そもそも作れない。
      #
      # 対応物が無くて落としたもの:
      #   hkill-all / hdel-all  herdr に kill-all-sessions / delete-all-sessions が
      #                         無い。近いのは `herdr server stop` (今動いている
      #                         server を止める) だが対象が違うので、この名前には
      #                         しない (server stop は下の hsvstop)
      #   worktree / workspace / tab / pane / agent
      #                         socket API を直に叩いて生の JSON を吐く。中から
      #                         スクリプトで使うためのもので対話用ではないため、
      #                         session 系だけを入れている
      #
      # 同じ名前を bash (bash.nix の shellAliases) と Windows の PowerShell
      # (win/powershell/dotfiles.ps1 の function・alias と略語の表) にも置いている。足す・直すときは 3 つをそろえる。
      h = "herdr";
      # 無ければ作る / 在れば繋ぐ (`--session` の "Use or create")。zss にあった
      # EXITED 判定と作り直しは herdr 側が面倒を見るので要らない。
      hss = "herdr --session";
      hls = "herdr session list";
      ha = "herdr session attach";
      # zellij の kill-session 相当。herdr の語彙では stop なので、名前
      # (kill) と実体 (stop) がずれる。指の記憶を zellij と揃える方を採った。
      hkill = "herdr session stop";
      hdel = "herdr session delete";

      # ここから下は herdr 固有 (tmux / zellij に対応物が無い)。
      hst = "herdr status";
      # config.toml を直して home-manager switch した後、herdr を落とさずに
      # 反映させる。herdr の中なら prefix + shift + r で同じことができる。
      hreload = "herdr server reload-config";
      # 今動いている herdr server を止める。hkill (= session stop) と「stop」が
      # 紛らわしいので、hstop ではなく server の sv を挟む。
      hsvstop = "herdr server stop";
      # SSH 越しに別のマシンの herdr server へ attach する (`hr <ssh-target>`)。
      # 後ろに `--session <name>` を続ければ、その session に入る。r は remote の r。
      hr = "herdr --remote";

    }
    # Claude Code を入れるホスト (dotfiles.claude.enable。既定はグループで決まり、all で on) だけに置く
    // lib.optionalAttrs config.dotfiles.claude.enable {
      #########################
      # Claude Code
      #########################
      # Remote Control を有効にし (--remote-control。claude.ai/code やモバイルアプリから
      # 操作できる)、権限の確認を飛ばし (--dangerously-skip-permissions)、effort を max、
      # モデルを Opus 5.5 に固定して claude を起動する。
      # --remote-control は省略できる名前 ([name]) を取り、すぐ後ろの語が - で始まらなければ
      # セッションの名前として読む。c が足す引数の末尾に置くので、= で空の値を渡し
      # (--remote-control=)、後ろに続く語を名前として取らせない (= を外すと、c "質問" の質問が
      # 名前になり、最初のプロンプトとして渡らない)。空の値は名前なしと同じに読まれ
      # (claude 2.1.305 の JS で確かめた)、c "質問" の質問は最初のプロンプトになる。
      # Remote Control が使えない環境 (claude.ai のサブスクリプションで
      # ログインしていない・組織のポリシーで無効など) では警告を出して無視し、そのまま起動する。
      # c は以前 c-func (git commit -m "$*") を呼んでいた。git commit -m は gcm で打てる。
      # 同じ名前・同じ中身を bash (bash.nix の shellAliases) と Windows の PowerShell
      # (win/powershell/dotfiles.ps1 の function と略語の表) にも置き、herdr-app の prefix の mod
      # (win/herdr-app/mods/pjp-prefix/main.js の CLAUDE。worktree を作って Claude Code を起こす argv。
      # argv では abbr が広がらないので中身を並べる) にも同じ引数を並べている。直すときは 4 つをそろえる
      # (Windows の runner の試験 claude_argv_matches_c が 4 つを突き合わせる。dotfiles.ps1 の略語の表は
      # win/powershell/dotfiles.Tests.ps1 が function と突き合わせる)。
      c = "claude --dangerously-skip-permissions --effort max --model claude-opus-5-5 --remote-control=";
      # 組み立てる claude のコマンド行をいつも見せ、その項目 (アカウント (素の claude と claude-<名前>)・effort・モデル・
      # 権限・Remote Control) を矢印キーで選んで起こす (claude-selector。nix/pkgs/claude-selector。この module ではなく
      # modules/claude.nix が入れる)。打ってすぐ Enter で c から --remote-control= を外した中身 (並びは effort → モデル →
      # 権限で、c とは並びだけが違う) で起こす。cs の後ろの引数 (cs -c・cs "質問") は組み立てた引数の後ろにそのまま付く。
      # 同じ名前・同じ中身を bash (bash.nix の shellAliases) と Windows の PowerShell (win/powershell/dotfiles.ps1 の
      # function と略語の表) にも置いている。直すときは 3 つをそろえる (Windows の runner の試験 cs_is_the_same_everywhere が
      # 3 つを突き合わせる。dotfiles.ps1 の略語の表は win/powershell/dotfiles.Tests.ps1 が function と突き合わせる)。
      cs = "claude-selector";
    }
    # Antigravity (agy) を入れるホスト (dotfiles.agy.enable。既定はグループで決まり、all で on) だけに置く
    // lib.optionalAttrs config.dotfiles.agy.enable {
      #########################
      # Antigravity (agy)
      #########################
      # agy-git (modules/agy.nix が PATH に置くラッパー) 経由で git の環境変数だけを agy へ渡し、
      # 権限の確認を飛ばして Remote Control を有効にして起動する。
      # agy の --remote-control は Go の bool flag なので末尾に = を付けない。
      # モデルと effort は ~/.gemini/antigravity-cli/settings.json の設定を邪魔しないよう指定しない。
      # 直すときは bash.nix の alias と win/powershell/dotfiles.ps1 の function・略語の表とそろえる。
      a = "agy-git --dangerously-skip-permissions --remote-control";
    }
    # Codex CLI を入れるホスト (dotfiles.codex.enable) だけに置く
    // lib.optionalAttrs config.dotfiles.codex.enable {
      #########################
      # Codex CLI
      #########################
      # codex-git (modules/codex.nix が PATH に置くラッパー) 経由で git の環境変数だけを codex へ渡し、
      # 承認とサンドボックスをバイパスして起動する。
      # 直すときは bash.nix の alias と win/powershell/dotfiles.ps1 の function・略語の表とそろえる。
      x = "codex-git --dangerously-bypass-approvals-and-sandbox";
    };

    functions = {
      #########################
      # 複製元: 250_alias
      #########################
      echo-PATH = {
        description = "Display PATH entries one per line";
        body = ''
          for p in $PATH
            echo $p
          end
        '';
      };

      touch-vscode-workspace = {
        description = "Create a VSCode workspace file";
        body = ''
          set -l workspace_name $argv[1]
          if test -z "$workspace_name"
            set workspace_name workspace
          end
          set -l workspace_file "$workspace_name.code-workspace"
          if test -f $workspace_file
            echo "File already exists: $workspace_file"
            return 1
          end
          echo '{
            "folders": [
              {
                "path": "."
              }
            ],
            "settings": {}
          }' >$workspace_file
        '';
      };

      ssh-copy-id-custom = {
        description = "Copy SSH key to remote host";
        body = ''
          set -l pubkey_file ~/.ssh/id_ed25519.pub
          set -l ssh_host $argv[1]
          xargs -I{} ssh $ssh_host "echo {} >> .ssh/authorized_keys" <$pubkey_file
        '';
      };

      datetime-format = {
        description = "Print current datetime";
        body = ''
          set -l sep $argv[1]
          if test -z "$sep"
            set sep -
          end
          printf "%s" (date "+%Y$sep%m$sep%dT%H%M%S")
        '';
      };

      hatch-env-find-python = {
        description = "Find python in hatch env";
        body = ''
          echo (hatch env find $argv)/bin/python
        '';
      };

      #########################
      # 複製元: 201_git
      #########################
      # remote を読むもの (remote show・fetch・pull) は gitFetch で打つ (上の let)。
      # git_get_default_branch は stderr を捨てない (bash と同じ)。git gh が止まったときの案内
      # (gh auth login・gfp-base) が、呼んだ側 (git_fetch_base・git_branch_cleanup) の前に見えるように。
      git_get_default_branch.body = ''
        ${gitFetch} remote show origin | head -n 5 | sed -n '/HEAD branch/s/.*: //p'
      '';

      git_fetch_branch.body = ''
        ${gitFetch} fetch origin "$argv[1]:$argv[1]"
      '';

      git_fetch_base.body = ''
        git_fetch_branch (git_get_default_branch)
      '';

      git_push_set_upstream.body = ''
        set -l remote (test (count $argv) -ge 1; and echo $argv[1]; or echo origin)
        set -l git_branch_name (git rev-parse --abbrev-ref HEAD 2>/dev/null)
        if test -n "$git_branch_name"
            git push --set-upstream $remote $git_branch_name
        end
      '';

      git_commit_WIP.body = ''
        set -l msg (git log -1 --format=%s | tr -d '\n')
        if string match -qr '^WIP' -- $msg
            git reset --soft HEAD~1
            git commit -m "$msg"
        else
            git commit -m "WIP: temporarily commit"
        end
      '';

      git_branch_cleanup.body = ''
        set -l main_branch (test (count $argv) -ge 1; and echo $argv[1]; or git_get_default_branch)
        git switch $main_branch
        and ${gitFetch} fetch --prune
        and ${gitFetch} pull
        and git branch --merged | string match -rv '\*' | string match -rv $main_branch | xargs git branch -d
      '';

      git_branch_cleanup_force.body = ''
        set -l main_branch (test (count $argv) -ge 1; and echo $argv[1]; or git_get_default_branch)
        git switch $main_branch
        and ${gitFetch} fetch --prune
        and ${gitFetch} pull
        and git branch | string match -rv '\*' | string match -rv $main_branch | xargs git branch -D
      '';

      git_fetch_pull_request.body = ''
        set -l pr_num $argv[1]
        ${gitFetch} fetch origin "pull/$pr_num/head:pr$pr_num"
      '';

      #########################
      # 複製元: 252_alias_mise
      #########################
      _mise_lock_to_current.body = ''
        mise use $argv --pin (mise ls --current --json | jq -r 'to_entries[] | "\(.key)@\(.value[0].version)"')
      '';

      mise_lock_to_current_global = {
        description = "Pin current tool versions to global mise config";
        body = ''
          _mise_lock_to_current -g
        '';
      };

      #########################
      # 複製元: 253_alias_terminal_mux
      #########################
      # NOTE: 参照先は Stage 3 で ~/.config/tmux/ へ配置したものに書き換えている
      #       (元は ~/dotfiles/tmux/interactive_shell.tmux.conf)
      tss = {
        description = "tmux start session";
        body = ''
          set -l session_name $argv[1]
          if test -z "$session_name"
            echo "Usage: tss <session_name>"
            return 1
          end
          tmux -f ~/.config/tmux/interactive_shell.tmux.conf new -s $session_name
        '';
      };

      tmux-cwd = {
        description = "Change tmux session directory";
        body = ''
          tmux command-prompt -I "$PWD" -p "New session dir:" "attach -c %1"
        '';
      };

      css = {
        description = "attach to shogun tmux session";
        body = ''
          set -l s "shogun-$fish_pid"
          set -l cols (tput cols 2>/dev/null; or echo 80)
          tmux new-session -d -t shogun -s "$s" 2>/dev/null
          and tmux set-option -t "$s" destroy-unattached on 2>/dev/null

          if test "$cols" -lt 80
            tmux new-window -t "$s" -n mobile 2>/dev/null
            tmux attach-session -t "$s:mobile" 2>/dev/null
            or tmux attach-session -t shogun
          else
            tmux attach-session -t "$s" 2>/dev/null
            or tmux attach-session -t shogun
          end
        '';
      };

      csm = {
        description = "attach to multiagent tmux session";
        body = ''
          set -l s "multi-$fish_pid"
          set -l cols (tput cols 2>/dev/null; or echo 80)
          tmux new-session -d -t multiagent -s "$s" 2>/dev/null
          and tmux set-option -t "$s" destroy-unattached on 2>/dev/null

          if test "$cols" -lt 80
            tmux new-window -t "$s" -n mobile 2>/dev/null
            tmux attach-session -t "$s:mobile" 2>/dev/null
            or tmux attach-session -t multiagent
          else
            tmux attach-session -t "$s" 2>/dev/null
            or tmux attach-session -t multiagent
          end
        '';
      };

      screen-kill-session = {
        description = "Kill a screen session";
        body = ''
          screen -X -S $argv[1] kill
        '';
      };

      z = {
        description = "zellij with favorite shell";
        body = ''
          set -l _shell_path
          if set _shell_path (command -v fish)
            : # do nothing
          else if set _shell_path (command -v zsh)
            : # do nothing
          end

          if test -n "$_shell_path"
            set -x SHELL $_shell_path
          end
          zellij $argv
        '';
      };

      zss = {
        description = "zellij start session";
        body = ''
          set -l session_name $argv[1]
          if test -z "$session_name"
            echo "Usage: zss <session_name>"
            return 1
          end
          set -l session_line (zellij list-sessions 2>/dev/null | grep $session_name)
          if test -n "$session_line"
            if string match -q '*EXITED*' -- $session_line
              zellij delete-session $session_name
              z -s $session_name
            else
              echo "Already running! Run 'zellij attach $session_name' to attach to it."
            end
          else
            z -s $session_name
          end
        '';
      };

      #########################
      # 複製元: 254_alias_fzf
      #########################
      cdrepo = {
        description = "cd to ghq repository";
        body = ''
          if not command -v ghq &>/dev/null
            echo "ghq is not installed"
            return 1
          end
          if not command -v fzf &>/dev/null
            echo "fzf is not installed"
            return 1
          end

          set -l repodir (ghq list | fzf -1 +m) \
            && cd (ghq root)/$repodir
        '';
      };
    };

    interactiveShellInit = ''
      # 複製元: 010_fish_fisher (greeting 抑制)
      set -g fish_greeting

      # 複製元: 050_common
      fish_vi_key_bindings

      # 複製元: 200_tty
      set -gx GPG_TTY (tty)

      # 複製元: 000_constant (MANPATH)
      if command -q manpath
        set -l tmp (manpath -g 2>/dev/null)
        if test -n "$tmp"
          set -gx MANPATH $MANPATH $tmp
        end
      end

      # 複製元: 205_go_path
      # NOTE: cygpath による Windows 分岐は対象外なので移植していない
      if command -q go
        fish_add_path --prepend (go env GOPATH)/bin
      end

      # 複製元: 206_cargo_path
      if test -f ~/.cargo/env.fish
        source ~/.cargo/env.fish
      else if test -d ~/.cargo/bin
        fish_add_path --prepend ~/.cargo/bin
      end

      # 複製元: 175_k8s
      if command -q kubectl
        kubectl completion fish | source
      end

      # 複製元: 010_fish_fisher (fzf.fish のキーバインド)
      if type -q fzf_configure_bindings
        fzf_configure_bindings \
          --directory=alt-shift-f \
          --git_log=alt-shift-l \
          --git_status=alt-shift-s \
          --processes=alt-shift-p
      end

      # 複製元: 299_ssh_agent
      # 1password などで既に ssh-agent が動いていれば何もしない。
      # 動いていなければ保存済みの agent 情報を読み、それでも駄目なら新規起動する。
      #
      # NOTE: 元のコードには ssh-add の存在確認が無く、ssh-add が無い環境では
      #       起動のたびに "Unknown command: ssh-add" が 2 回出ていた。
      #       移植にあたってガードを追加している。
      #
      # NOTE: SSH_AUTH_SOCK が herdr の session ごとの固定名 (~/.ssh/agent.sock・
      #       ~/.ssh/agent.<session>.sock) の shell (= herdr の pane。modules/agent-link.nix) では
      #       何もしない (ADR 008・025)。理由と、ssh-add -l の判定を 1 回にまとめた理由は
      #       bash.nix の同じブロックに書いた (両シェルで同じ挙動に揃えてある)。
      #
      # NOTE: SSH_AUTH_SOCK が 1Password の SSH エージェント (~/.1password/agent.sock) の shell でも
      #       何もしない (ADR 022)。理由は bash.nix の同じブロック。
      if command -q ssh-add
        set -l SSH_AGENT_FILE "$HOME/.ssh-agent"

        if test "$SSH_AUTH_SOCK" != "$HOME/.ssh/agent.sock"
          and not string match -q -- "$HOME/.ssh/agent.*.sock" "$SSH_AUTH_SOCK"
          and test "$SSH_AUTH_SOCK" != "$HOME/.1password/agent.sock"
          and not ssh-add -l >/dev/null 2>&1
          if test -f $SSH_AGENT_FILE
            set -l auth_sock (grep SSH_AUTH_SOCK $SSH_AGENT_FILE | sed 's/.*=\([^;]*\);.*/\1/')
            set -l agent_pid (grep SSH_AGENT_PID $SSH_AGENT_FILE | sed 's/.*=\([^;]*\);.*/\1/')
            if test -n "$auth_sock"
              set -gx SSH_AUTH_SOCK $auth_sock
            end
            if test -n "$agent_pid"
              set -gx SSH_AGENT_PID $agent_pid
            end
          end

          if not ssh-add -l >/dev/null 2>&1
            if not set -q SSH_AGENT_PID; or test -z "$SSH_AGENT_PID"
              ssh-agent >$SSH_AGENT_FILE
              set -l auth_sock (grep SSH_AUTH_SOCK $SSH_AGENT_FILE | sed 's/.*=\([^;]*\);.*/\1/')
              set -l agent_pid (grep SSH_AGENT_PID $SSH_AGENT_FILE | sed 's/.*=\([^;]*\);.*/\1/')
              if test -n "$auth_sock"
                set -gx SSH_AUTH_SOCK $auth_sock
              end
              if test -n "$agent_pid"
                set -gx SSH_AGENT_PID $agent_pid
              end
            end

            if test -f "$HOME/.ssh/id_ed25519"
              ssh-add "$HOME/.ssh/id_ed25519" 2>/dev/null
            end
          end
        end
      end

      # herdr の pane の中では、リンク (OSC 8) を出せる端末だと FORCE_HYPERLINK=1 で伝える (TKT-270)。
      #
      # herdr は ui.mouse_capture が true (既定) の間、pane が出したリンクを外の端末へ渡さず、自分で持って
      # Ctrl+クリックを受ける。label だけのリンクは、pane のアプリが OSC 8 で出さないと開く先が分からない。
      # pane の env は TERM_PROGRAM=herdr・TERM=xterm-256color で、Claude Code は FORCE_HYPERLINK・TERM_PROGRAM
      # などの env でリンクを出せるかを決めるので、出せない端末と判断し、Link で描くもの (問いの上に footer を出す mod の
      # バッジなど) を「label の後ろに薄い URL」の形にする (label を押しても開かない。本体の footer はこの判断によらず
      # リンクを出す)。
      #
      # pane のシェルで立てるので、claude の起動の仕方 (c・claude-<名前>・herdr agent start) によらず効く。
      # その代わり pane で打つほかのコマンドと Claude の Bash tool のコマンドにも引き継がれ、FORCE_HYPERLINK を
      # 読む CLI は出力がパイプでもリンクの制御文字を混ぜうる (1 回だけ止めるなら FORCE_HYPERLINK=0 を付ける)。
      # すでに値がある shell (FORCE_HYPERLINK=0 で herdr を起こしたなど) では触らない。
      # 採らなかった置き場所は nix/README.md「herdr の中の Claude Code にリンクを出させる」。
      # bash.nix の initExtra にも同じブロックがある (herdr の pane のシェルを bash にしたとき用)。
      if test -n "$HERDR_ENV"; and not set -q FORCE_HYPERLINK
        set -gx FORCE_HYPERLINK 1
      end

      # マシンローカルの環境変数。home-manager の管理下には置かない。
      # bash.nix の initExtra と同じファイルを同じ形式で読む
      # (形式と、home.sessionVariables を使わない理由はそちらのコメント)。
      #
      # fish には値の展開が無いので、bash 側を export "KEY=VALUE" にして
      # 展開しない方へ揃えてある。識別子で始まる行だけに絞ってあるのも同じ理由。
      set -l _config_home $XDG_CONFIG_HOME
      if test -z "$_config_home"
        set _config_home "$HOME/.config"
      end
      set -l _env_file "$_config_home/pjp/env"
      if test -f "$_env_file"
        for _line in (cat "$_env_file")
          if string match -qr '^[A-Za-z_][A-Za-z0-9_]*=' -- $_line
            set -l _kv (string split -m1 '=' -- $_line)
            set -gx $_kv[1] $_kv[2]
          end
        end
      end
    '';
  };
}
