# WSL + 1Password のマシンにだけ入る op・op-reason・op-reason-log・op-reason-ssh (home/modules/op-reason.nix が pkgs/op-reason を包んだもの) と、
# Claude の hook に知らせる claude-op-reason.json を確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、CI の `nix flake check --all-systems --no-build`
# (全 system の評価) でも落ちる。flake.nix の checks (op-reason-state) から呼ぶ。ビルドして確かめる項目は Linux の checks に
# だけ置く (WSL は Linux)。wrapper そのものの動き (理由・lock・窓・記録・補完) は op-reason の repo のテストが確かめる。
#
# ## 確かめること
#
#   評価時 (assert)
#     - wsl.enable と onePassword.enable が両方 true のマシンの home.packages に op (mainProgram) の package が 1 つ入る
#     - WSL だけ・1Password だけ・どちらも無しのマシンには入らない
#     - 包みが既定にする OPREASON_EXE は、Install-OpReason.ps1 の既定の置き場所 (%LOCALAPPDATA%\Programs\op-reason) の op-reason.exe
#       を、wsl.windowsUserName (無ければ wsl.onePassword.windowsUserName) で組み立てた WSL のパス
#     - claude-op-reason.json は、入るマシンで enable が true、ほかで false。どちらも改行で終わる。SSH の中継の欄 sshRelay
#       ({"enable": <bool>, "mode": "<モード>"}) はどのマシンにも書き、既定は enable が false・mode が per-call
#     - claude-op-reason.json の exe は、包みが既定にする OPREASON_EXE と同じ op-reason.exe の WSL のパス (Windows のユーザー名の
#       無いマシンは null。hook が中継の --status を打つ op-reason.exe)
#     - SSH の中継 (dotfiles.opReason.sshRelay) を使うマシンの sshRelay は enable が true で、mode は option の値 (show-only も)
#     - op-reason.json の hook (SSH の理由の hook を登録するか) は、中継を使うマシンだけ enable が true で、command は profile の
#       bin の op-reason。ほかのマシン (入らないマシンも) は enable が false・command が null
#     - hook の設定 ~/.config/op-reason/hook.json は、入るマシン (中継を使わないマシンも) に files/op-reason/hook.json を置き、
#       入らないマシンには置かない
#     - 中継を使うマシンの ~/.local/bin/ssh は op-reason-ssh を起こす files/bin/ssh-wsl-op-reason.sh、使わない WSL + 1Password の
#       マシンは今の files/bin/ssh-wsl.sh のまま (WSL + 1Password でないマシンには置かない)
#     - 中継は、Windows の受け持ちを runner に切り替えた (win/ を配らない) WSL + 1Password のマシンでだけ使える (win/ を配る WSL・
#       1Password の無い WSL・WSL でないマシンで on にすると評価で止まる)
#     - Claude の hook (op-reason-guard.sh) は、入らないマシンにも repo の script から実行できるファイルとして置かれる
#       (hook は claude-op-reason.json を読んで黙る)
#     - fish の op と op-reason の補完 (~/.config/fish/completions/op.fish・op-reason.fish) は入るマシンにだけ置き、中身は
#       pkgs/op-reason が出したもの (ほかのマシンは fish に同梱の op の補完のまま)
#   ビルド時 (このランナーの system だけ)
#     - 入るマシンの profile の bin/op・bin/op-reason・bin/op-reason-log・bin/op-reason-ssh は、この包みのもの。入らないマシンの
#       profile に bin/op は無い
#     - profile の op-reason --version は、呼ぶ側の PATH に何も無くても pkgs/op-reason の版を出す
#     - profile の op は、op.exe が無ければ 127 で断り、op-reason の記録 (~/.local/state/op-reason/log.jsonl) に refused の
#       no-op-exe を書く。包みは表示の言語を決めない (OPREASON_LANG が無ければ英語で、LANG=ja_JP.UTF-8 でも英語。
#       OPREASON_LANG=ja なら日本語。op-reason は 0.2.0 から LANG などで決めない)
#     - op.exe があって op-reason.exe が無ければ、既定の OPREASON_EXE の場所を断りの文に出して 127 (no-exe)。環境に
#       OPREASON_EXE があれば、そちらを探す (既定は --set-default)
#     - profile の op-reason-log は、呼び名どおり記録を見る道具として動き、上の断りを表に出す
#     - profile の op-reason-ssh は、呼び名どおり ssh.exe (OPREASON_SSH_EXE の偽物) を引数そのままで起こしてその終了コードで終わり、
#       呼び出しの事実を頭の引数 -o#OPREASON_SSH_CALL=<base64> で渡す (0.10.0 から。事実と理由は ssh.exe の環境に置かない)。
#       ssh.exe が無ければ 127 で断る。op の記録には書かない
#     - 置いた hook.json を、この版の op-reason --hook claude が読む: hc exec には --env で理由 (pct:) と出どころを足し、hc run には
#       足さない (hc run は --env を受けない)。ssh-commands の pf は ssh として、理由が無ければ止める
#     - 置いた補完を fish が読むと、op を呼ばずに op <Tab> の候補 (item など) と --reason を出す
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  configWith =
    args:
    (mkHome (
      {
        username = "tester";
        inherit system;
        # Claude の hook (op-reason-guard.sh) は Claude Code 一式と一緒に置く。Claude Code は minimum に入らないので足す
        claude.enable = true;
      }
      // args
    )).config;

  wslOp = configWith {
    wsl = {
      enable = true;
      windowsUserName = "alice";
    };
    onePassword.enable = true;
  };
  # 1Password だけ別の Windows のユーザー名を書いたマシン (wsl.windowsUserName が無い)
  wslOpOnly1p = configWith {
    wsl = {
      enable = true;
      onePassword.windowsUserName = "bob";
    };
    onePassword.enable = true;
  };
  wslOnly = configWith { wsl.enable = true; };
  opOnly = configWith { onePassword.enable = true; };
  plain = configWith { };

  # op-reason の SSH の中継を使うマシン (Windows の受け持ちを runner に切り替えた WSL + 1Password。win/ は配らない。
  # dotfiles.opReason.sshRelay。ホストは modules で書く)
  relayWsl = {
    enable = true;
    windowsUserName = "alice";
    windowsFiles.enable = false;
  };
  relayWith =
    sshRelay:
    configWith {
      wsl = relayWsl;
      onePassword.enable = true;
      modules = [ { dotfiles.opReason.sshRelay = sshRelay; } ];
    };
  wslRelay = relayWith { enable = true; };
  wslRelayShowOnly = relayWith {
    enable = true;
    mode = "show-only";
  };
  # Windows の受け持ちが runner の WSL + 1Password で、中継を使わないマシン
  wslRunnerNoRelay = relayWith { };
  # home-manager は assertion が落ちていると config を読んだ時点で throw する ("Failed assertions")。評価で止まれば success が false
  relayRefused =
    args:
    builtins.tryEval
      (configWith (args // { modules = [ { dotfiles.opReason.sshRelay.enable = true; } ]; }))
      .home.username;
  # win/ を配る (Windows の受け持ちが WSL の) WSL・1Password の無い WSL・WSL でないマシンで中継を on にする
  relayWithFiles = relayRefused {
    wsl = relayWsl // {
      windowsFiles.enable = true;
    };
    onePassword.enable = true;
  };
  relayWithoutOp = relayRefused { wsl = relayWsl; };
  relayNotWsl = relayRefused { onePassword.enable = true; };
  sshWrapper = cfg: cfg.home.file.".local/bin/ssh" or null;

  isOp = p: (p.meta.mainProgram or null) == "op";
  opOf = cfg: builtins.filter isOp cfg.home.packages;
  state = cfg: cfg.home.file.".local/state/dotfiles/op-reason.json".text;
  hook = cfg: cfg.home.file.".claude/hooks/op-reason-guard.sh";
  hookJson = cfg: cfg.xdg.configFile."op-reason/hook.json" or null;
  hookState = cfg: (builtins.fromJSON (state cfg)).hook;
  hookOff = {
    enable = false;
    command = null;
  };
  hookOn = cfg: {
    enable = true;
    command = "${cfg.home.profileDirectory}/bin/op-reason";
  };
  fishCompletion = cfg: name: cfg.xdg.configFile."fish/completions/${name}.fish" or null;
  hasFishCompletion = cfg: fishCompletion cfg "op" != null || fishCompletion cfg "op-reason" != null;
  exeFor = user: "/mnt/c/Users/${user}/AppData/Local/Programs/op-reason/op-reason.exe";

  # 入るマシンの op の package (無ければ null。無いことは最初の項目で落とすので、ほかの項目は null で投げずに外れにする)
  opPkg =
    cfg:
    let
      found = opOf cfg;
    in
    if found == [ ] then null else lib.head found;
  pkg = opPkg wslOp;
  unwrapped = pkg.unwrapped;

  cases = [
    {
      name = "WSL + 1Password のマシンの home.packages に op の package が 1 つ入る";
      ok = lib.length (opOf wslOp) == 1;
    }
    {
      name = "WSL だけ・1Password だけ・どちらも無しのマシンには入らない";
      ok = opOf wslOnly == [ ] && opOf opOnly == [ ] && opOf plain == [ ];
    }
    {
      name = "OPREASON_EXE の既定は Install-OpReason.ps1 の既定の置き場所の op-reason.exe (wsl.windowsUserName か wsl.onePassword.windowsUserName)";
      ok =
        pkg != null
        && opPkg wslOpOnly1p != null
        && pkg.exePath == exeFor "alice"
        && (opPkg wslOpOnly1p).exePath == exeFor "bob";
    }
    {
      name = "claude-op-reason.json は入るマシンで enable が true、中継は既定で使わない (sshRelay の enable が false・mode が per-call)";
      ok =
        lib.all
          (
            cfg:
            builtins.fromJSON (state cfg) == {
              enable = true;
              exe = exeFor "alice";
              sshRelay = {
                enable = false;
                mode = "per-call";
              };
              hook = hookOff;
            }
          )
          [
            wslOp
            wslRunnerNoRelay
          ];
    }
    {
      name = "claude-op-reason.json は入らないマシンで enable が false、中継も false (Windows のユーザー名が無いので exe は null)";
      ok =
        lib.all
          (
            cfg:
            builtins.fromJSON (state cfg) == {
              enable = false;
              exe = null;
              sshRelay = {
                enable = false;
                mode = "per-call";
              };
              hook = hookOff;
            }
          )
          [
            wslOnly
            opOnly
            plain
          ];
    }
    {
      name = "中継を使うマシンの claude-op-reason.json の sshRelay は enable が true で、mode は option の値 (既定 per-call)";
      ok =
        (builtins.fromJSON (state wslRelay)).sshRelay == {
          enable = true;
          mode = "per-call";
        }
        &&
          (builtins.fromJSON (state wslRelayShowOnly)).sshRelay == {
            enable = true;
            mode = "show-only";
          };
    }
    {
      name = "op-reason.json の hook は、中継を使うマシンだけ enable が true で command が profile の bin の op-reason (show-only も)";
      ok =
        hookState wslRelay == hookOn wslRelay
        && hookState wslRelayShowOnly == hookOn wslRelayShowOnly
        && lib.hasSuffix "/bin/op-reason" (hookState wslRelay).command;
    }
    {
      name = "hook.json は入るマシン (中継を使わないマシンも) に files/op-reason/hook.json を置き、入らないマシンには置かない";
      ok =
        lib.all
          (cfg: hookJson cfg != null && "${(hookJson cfg).source}" == "${../files/op-reason/hook.json}")
          [
            wslOp
            wslRunnerNoRelay
            wslRelay
          ]
        && lib.all (cfg: hookJson cfg == null) [
          wslOnly
          opOnly
          plain
        ];
    }
    {
      name = "claude-op-reason.json の exe は包みの OPREASON_EXE と同じ (wsl.onePassword.windowsUserName だけのマシンも。中継を使うマシンも)";
      ok =
        (builtins.fromJSON (state wslOpOnly1p)).exe == exeFor "bob"
        && (builtins.fromJSON (state wslRelay)).exe == exeFor "alice"
        && pkg != null
        && (builtins.fromJSON (state wslOp)).exe == pkg.exePath;
    }
    {
      name = "中継を使うマシンの ~/.local/bin/ssh は files/bin/ssh-wsl-op-reason.sh (実行できる)、使わないマシンは files/bin/ssh-wsl.sh のまま";
      ok =
        "${(sshWrapper wslRelay).source}" == "${../files/bin/ssh-wsl-op-reason.sh}"
        && (sshWrapper wslRelay).executable
        && "${(sshWrapper wslRelayShowOnly).source}" == "${../files/bin/ssh-wsl-op-reason.sh}"
        && "${(sshWrapper wslOp).source}" == "${../files/bin/ssh-wsl.sh}"
        && "${(sshWrapper wslRunnerNoRelay).source}" == "${../files/bin/ssh-wsl.sh}"
        && sshWrapper plain == null;
    }
    {
      name = "win/ を配る WSL・1Password の無い WSL・WSL でないマシンで中継を on にすると、評価で止まる";
      ok = !relayWithFiles.success && !relayWithoutOp.success && !relayNotWsl.success;
    }
    {
      name = "claude-op-reason.json は改行で終わる";
      ok = lib.hasSuffix "\n" (state wslOp) && lib.hasSuffix "\n" (state plain);
    }
    {
      name = "hook は入るマシンにも入らないマシンにも、repo の script から実行できるファイルとして置かれる";
      ok =
        lib.all
          (
            cfg:
            (hook cfg).executable && "${(hook cfg).source}" == "${../files/claude/hooks/op-reason-guard.sh}"
          )
          [
            wslOp
            plain
          ];
    }
    {
      name = "fish の op と op-reason の補完は入るマシンにだけ置き、中身は pkgs/op-reason が出したもの";
      ok =
        pkg != null
        && fishCompletion wslOp "op" != null
        && fishCompletion wslOp "op-reason" != null
        # 中身のパスは op-reason の package の出力で、package は Linux にしか無い (ほかの system で評価すると止まる)
        && (
          !buildChecks
          || (
            "${(fishCompletion wslOp "op").source}" == "${unwrapped}/share/fish/vendor_completions.d/op.fish"
            &&
              "${(fishCompletion wslOp "op-reason").source}"
              == "${unwrapped}/share/fish/vendor_completions.d/op-reason.fish"
          )
        )
        && !(hasFishCompletion wslOnly)
        && !(hasFishCompletion opOnly)
        && !(hasFishCompletion plain);
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
  buildChecks = pkgs.stdenv.hostPlatform.isLinux;
in
assert lib.assertMsg (failed == [ ])
  "op-reason-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "op-reason-state" { nativeBuildInputs = lib.optional buildChecks pkgs.fish; } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  ${lib.optionalString buildChecks ''
    profile=${wslOp.home.path}
    for bin in op op-reason op-reason-log op-reason-ssh; do
      got=$(readlink -f "$profile/bin/$bin")
      if [[ $got != "$(readlink -f "${pkg}/bin/$bin")" ]]; then
        echo "op-reason-state: 入るマシンの profile の bin/$bin が ${pkg} のものでなく $got" >&2
        exit 1
      fi
    done
    echo "ok   入るマシンの profile の bin/op・bin/op-reason・bin/op-reason-log・bin/op-reason-ssh は、この包みのもの"

    if [[ -e ${plain.home.path}/bin/op ]]; then
      echo "op-reason-state: 入らないマシンの profile に bin/op がある" >&2
      exit 1
    fi
    echo "ok   入らないマシンの profile に bin/op は無い"

    got=$(env -i PATH=/nonexistent HOME="$TMPDIR/v" "$profile/bin/op-reason" --version)
    if [[ $got != "op-reason ${unwrapped.version}" ]]; then
      echo "op-reason-state: profile の op-reason --version が「op-reason ${unwrapped.version}」でなく「$got」" >&2
      exit 1
    fi
    echo "ok   profile の op-reason --version は、PATH が無くても pkgs/op-reason の版を出す"

    # op.exe が無い: 127 で断り、記録に no-op-exe。包みは言語を決めない (OPREASON_LANG が無ければ英語で、LANG=ja_JP.UTF-8 でも
    # 英語。OPREASON_LANG=ja なら日本語。窓で選んだ言語の控え (~/.local/state/op-reason/lang.json) は、この HOME には無い)
    home=$TMPDIR/h1
    mkdir -p "$home"
    rc=0
    env -i PATH=/nonexistent HOME="$home" "$profile/bin/op" --reason "試す" item get x >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    if [[ $rc != 127 ]] || ! grep -q 'op.exe was not found' "$TMPDIR/err" \
      || ! grep -q '"why":"no-op-exe"' "$home/.local/state/op-reason/log.jsonl"; then
      echo "op-reason-state: op.exe の無い op が 127 で英語の断りを出して記録に書かない (rc=$rc): $(cat "$TMPDIR/err")" >&2
      exit 1
    fi
    rc=0
    env -i PATH=/nonexistent HOME="$home" LANG=ja_JP.UTF-8 "$profile/bin/op" --reason "試す" item get x \
      >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    if [[ $rc != 127 ]] || ! grep -q 'op.exe was not found' "$TMPDIR/err"; then
      echo "op-reason-state: LANG=ja_JP.UTF-8 の op が 127 で英語の断りを出さない (rc=$rc): $(cat "$TMPDIR/err")" >&2
      exit 1
    fi
    rc=0
    env -i PATH=/nonexistent HOME="$home" OPREASON_LANG=ja "$profile/bin/op" --reason "試す" item get x \
      >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    if [[ $rc != 127 ]] || ! grep -q 'op.exe が見つかりません' "$TMPDIR/err"; then
      echo "op-reason-state: OPREASON_LANG=ja の op が 127 で日本語の断りを出さない (rc=$rc): $(cat "$TMPDIR/err")" >&2
      exit 1
    fi
    if [[ -e $home/.local/state/op-reason/lang.json ]]; then
      echo "op-reason-state: 断っただけの op が、窓で選んだ言語の控え (lang.json) を書いた" >&2
      exit 1
    fi
    echo "ok   profile の op は、op.exe が無ければ 127 で断り、記録に no-op-exe を書く。言語は LANG で決まらず (英語)、OPREASON_LANG=ja なら日本語"

    # op.exe はあるが op-reason.exe が無い: 既定の OPREASON_EXE の場所を断りの文に出す。環境の OPREASON_EXE が勝つ
    touch "$TMPDIR/op.exe"
    rc=0
    env -i PATH=/nonexistent HOME="$home" OPREASON_OP_EXE="$TMPDIR/op.exe" "$profile/bin/op" --reason "試す" item get x \
      >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    if [[ $rc != 127 ]] || ! grep -qF '${pkg.exePath}' "$TMPDIR/err" \
      || ! grep -q '"why":"no-exe"' "$home/.local/state/op-reason/log.jsonl"; then
      echo "op-reason-state: op-reason.exe の無い op が既定の場所を出して 127 (no-exe) で終わらない (rc=$rc): $(cat "$TMPDIR/err")" >&2
      exit 1
    fi
    rc=0
    env -i PATH=/nonexistent HOME="$home" OPREASON_OP_EXE="$TMPDIR/op.exe" OPREASON_EXE=/x/op-reason.exe \
      "$profile/bin/op" --reason "試す" item get x >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    if [[ $rc != 127 ]] || ! grep -qF '(/x/op-reason.exe)' "$TMPDIR/err"; then
      echo "op-reason-state: 環境の OPREASON_EXE が既定に勝たない (rc=$rc): $(cat "$TMPDIR/err")" >&2
      exit 1
    fi
    echo "ok   op-reason.exe が無ければ既定の OPREASON_EXE の場所を出して 127 (no-exe)。環境の OPREASON_EXE が勝つ"

    if ! env -i PATH=/nonexistent HOME="$home" "$profile/bin/op-reason-log" --all >"$TMPDIR/log" 2>&1 \
      || ! grep -qF 'no op-reason.exe' "$TMPDIR/log"; then
      echo "op-reason-state: op-reason-log が記録の表を出さない: $(cat "$TMPDIR/log")" >&2
      exit 1
    fi
    echo "ok   profile の op-reason-log は記録を見る道具として動き、上の断りを表に出す"

    # op-reason-ssh: 偽の ssh.exe (引数と、環境に OPREASON_SSH_CALL・OPREASON_SSH_REASON があるかを書いて 7 で終わる) を、頭に事実の引数
    # -o#OPREASON_SSH_CALL=<base64> を足して (0.10.0 から)、続く引数そのままで起こす。事実と理由は ssh.exe の環境に置かない。無ければ 127
    home=$TMPDIR/h2
    mkdir -p "$home"
    printf '#!%s\nprintf "%%s\\n" "$@" >"%s/ssh-args"\n[[ -n $OPREASON_SSH_CALL$OPREASON_SSH_REASON ]] && echo env >"%s/ssh-env"\nexit 7\n' \
      "$BASH" "$TMPDIR" "$TMPDIR" >"$TMPDIR/ssh.exe"
    chmod +x "$TMPDIR/ssh.exe"
    rc=0
    env -i PATH=/nonexistent HOME="$home" OPREASON_SSH_EXE="$TMPDIR/ssh.exe" OPREASON_SSH_REASON="試す" \
      "$profile/bin/op-reason-ssh" -o "BatchMode yes" host true >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    args=$(cat "$TMPDIR/ssh-args")
    if [[ $rc != 7 ]] || [[ $args != '-o#OPREASON_SSH_CALL='* ]] || [[ ''${args#*$'\n'} != $'-o\nBatchMode yes\nhost\ntrue' ]] \
      || [[ -e $TMPDIR/ssh-env ]]; then
      echo "op-reason-state: profile の op-reason-ssh が ssh.exe を、頭に事実の引数を足して続く引数そのままで、環境に事実と理由を置かずに起こさない (rc=$rc): $args $(cat "$TMPDIR/err")" >&2
      exit 1
    fi
    rc=0
    env -i PATH=/nonexistent HOME="$home" "$profile/bin/op-reason-ssh" host >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    if [[ $rc != 127 ]] || ! grep -q 'ssh.exe was not found' "$TMPDIR/err"; then
      echo "op-reason-state: ssh.exe の無い op-reason-ssh が 127 で断らない (rc=$rc): $(cat "$TMPDIR/err")" >&2
      exit 1
    fi
    if [[ -e $home/.local/state/op-reason/log.jsonl ]]; then
      echo "op-reason-state: op-reason-ssh が op の記録 (log.jsonl) に書いた" >&2
      exit 1
    fi
    echo "ok   profile の op-reason-ssh は ssh.exe を、頭の -o#OPREASON_SSH_CALL=<base64> と続く引数そのままで起こし (環境に事実と理由を置かない)、その終了コードで終わる。無ければ 127"

    # 置いた hook.json を、この版の op-reason --hook claude が読む (OPREASON_HOOK_CONFIG で渡す)
    hookcfg=${(hookJson wslOp).source}
    hookrun() {
      env -i PATH=/nonexistent HOME="$TMPDIR/h3" OPREASON_HOOK_CONFIG="$hookcfg" "$profile/bin/op-reason" --hook claude
    }
    q=\'
    got=$(hookrun <<<'{"hook_event_name":"PreToolUse","tool_name":"Bash","permission_mode":"default","tool_input":{"command":"hc exec --on m -- make deploy","description":"Deploy it"}}')
    want='hc exec --env OPREASON_SSH_REASON=pct:Deploy%20it --env OPREASON_SSH_REASON_SOURCE=bash-description --on m -- make deploy'
    if [[ $got != *"export OPREASON_SSH_REASON=$q"'Deploy it'"$q"' OPREASON_SSH_REASON_SOURCE=bash-description; '"$want"* ]]; then
      echo "op-reason-state: hook.json の forward で、hc exec に --env の理由と出どころが付かない: $got" >&2
      exit 1
    fi
    got=$(hookrun <<<'{"hook_event_name":"PreToolUse","tool_name":"Bash","permission_mode":"default","tool_input":{"command":"hc run --on m -- make deploy","description":"Deploy it"}}')
    if [[ $got != *"; hc run --on m -- make deploy"'"'* ]] || [[ $got == *'--env'* ]]; then
      echo "op-reason-state: hc run に --env が付いた (hc run は --env を受けない): $got" >&2
      exit 1
    fi
    got=$(hookrun <<<'{"hook_event_name":"PreToolUse","tool_name":"Bash","permission_mode":"default","tool_input":{"command":"pf web","description":"Forward"}}')
    if [[ $got != *'"permissionDecision":"deny"'* ]] || [[ $got != *'(pf)'* ]]; then
      echo "op-reason-state: hook.json の ssh-commands の pf を、理由が無いのに止めない: $got" >&2
      exit 1
    fi
    echo "ok   置いた hook.json を op-reason --hook claude が読む: hc exec に --env の理由 (pct:) と出どころを足し、hc run には足さず、pf は理由が無ければ止める"

    # 置いた補完を fish の補完の置き場の頭に足し、偽の op (呼ばれたら印を書いて 2 で終わる) で op <Tab> の候補を見る
    mkdir -p "$TMPDIR/comp" "$TMPDIR/bin" "$TMPDIR/fish-home"
    cp ${(fishCompletion wslOp "op").source} "$TMPDIR/comp/op.fish"
    printf '#!%s\necho called >>%s/op.calls\nexit 2\n' "$BASH" "$TMPDIR" >"$TMPDIR/bin/op"
    chmod +x "$TMPDIR/bin/op"
    HOME="$TMPDIR/fish-home" PATH="$TMPDIR/bin:$PATH" \
      fish --no-config -c 'set -p fish_complete_path $argv[1]; complete -C "op "' "$TMPDIR/comp" >"$TMPDIR/cand"
    cut -f1 "$TMPDIR/cand" >"$TMPDIR/cand1"
    if ! grep -qx 'item' "$TMPDIR/cand1" || ! grep -qx -- '--reason' "$TMPDIR/cand1" || [[ -e $TMPDIR/op.calls ]]; then
      echo "op-reason-state: 置いた fish の補完で op <Tab> が item と --reason を出さないか、op を呼んだ: $(cat "$TMPDIR/cand1")" >&2
      exit 1
    fi
    echo "ok   置いた fish の補完は、op を呼ばずに op <Tab> の候補 (item と --reason) を出す"
  ''}
  touch $out
''
