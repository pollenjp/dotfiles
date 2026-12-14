# ask-reason を使うマシン (dotfiles.askReason.enable) に入る ask-reason (home/modules/ask-reason.nix が pkgs/ask-reason を包んだもの) と、
# hook の登録に要る値を知らせる ask-reason.json を確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、CI の `nix flake check --all-systems --no-build`
# (全 system の評価) でも落ちる。1 本だけ流すなら `nix build ./nix#checks.x86_64-linux.ask-reason-state`。ビルドして確かめる項目は
# Linux の checks にだけ置く (WSL は Linux)。ask-reason そのものの動き (規則・hook の答え・窓・記録) は ask-reason の repo のテストが確かめ、hook の
# 登録は bootstrap-{claude-hook,codex-hooks,agy-hooks}.test.sh が確かめる。
#
# ## 確かめること
#
#   評価時 (assert)
#     - all の WSL のマシン (既定で on) の home.packages に ask-reason (mainProgram) の package が 1 つ入る
#     - minimum の WSL のマシンと、all の WSL でない Linux のマシン (既定で off) には入らない。WSL でない Linux でも、ホストが true を
#       書けば入る
#     - 包みが既定にする ASK_REASON_EXE は、Install-AskReason.ps1 の既定の置き場所 (%LOCALAPPDATA%\Programs\ask-reason) の
#       ask-reason.exe を、wsl.windowsUserName (無ければ wsl.onePassword.windowsUserName) で組み立てた WSL のパス。WSL でない・Windows
#       のユーザー名が無いマシンは null (足さない)
#     - ask-reason.json は、入るマシンで enable と hook.enable が true、hook.command が profile の bin の ask-reason。入らないマシンは
#       どれも false で command が null。どちらも改行で終わる
#   ビルド時 (このランナーの system だけ。build するのは minimum のホストだけ。all の profile は道具が多く重い)
#     - 入るマシンの profile の bin/ask-reason は、この包みのもの。入らないマシンの profile に bin/ask-reason は無い
#     - profile の ask-reason --version は、呼ぶ側の PATH に何も無くても pkgs/ask-reason の版を出す
#     - 包みは、ask-reason が起こすコマンド (ask-reason run -- …) に、既定の ASK_REASON_EXE を渡す。環境に ASK_REASON_EXE があれば
#       そちらが勝つ。WSL でない Linux のマシンの包みは足さない
#     - 包みは表示の言語を決めない (ASK_REASON_LANG を渡さない)
#     - setup の bootstrap-{claude-hook,codex-hooks,agy-hooks}.sh が ask-reason.json から hook の command を読む jq の式 (script の
#       ask_hook= の行) は、この module が書いた ask-reason.json から、入るマシンでは profile の bin の ask-reason を、入らないマシンでは
#       空を読む (書く側と読む側の欄の名前が揃っている)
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
      }
      // args
    )).config;

  # 既定を確かめるだけの all のホスト (評価だけ。all の profile は道具が多く、build すると重い)
  wslAll = configWith {
    group = "all";
    wsl = {
      enable = true;
      windowsUserName = "alice";
    };
  };
  # build して確かめる WSL のホスト (minimum に ask-reason だけを足す)
  wslOn = configWith {
    group = "minimum";
    wsl = {
      enable = true;
      windowsUserName = "alice";
    };
    modules = [ { dotfiles.askReason.enable = true; } ];
  };
  # 1Password の側にだけ Windows のユーザー名を書いたマシン (wsl.windowsUserName が無い)
  wslAll1pName = configWith {
    group = "all";
    wsl = {
      enable = true;
      onePassword.windowsUserName = "bob";
    };
  };
  # Windows のユーザー名を書かない WSL
  wslNoName = configWith {
    group = "all";
    wsl.enable = true;
  };
  wslMinimum = configWith {
    group = "minimum";
    wsl = {
      enable = true;
      windowsUserName = "alice";
    };
  };
  linuxAll = configWith { group = "all"; };
  # WSL でない Linux で、ホストが true を書いたマシン (記録だけ)
  linuxOptIn = configWith {
    group = "minimum";
    modules = [ { dotfiles.askReason.enable = true; } ];
  };

  isAskReason = p: (p.meta.mainProgram or null) == "ask-reason";
  pkgsOf = cfg: builtins.filter isAskReason cfg.home.packages;
  pkgOf =
    cfg:
    let
      found = pkgsOf cfg;
    in
    if found == [ ] then null else lib.head found;
  state = cfg: cfg.home.file.".local/state/dotfiles/ask-reason.json".text;
  exeFor = user: "/mnt/c/Users/${user}/AppData/Local/Programs/ask-reason/ask-reason.exe";
  stateOn = cfg: {
    enable = true;
    hook = {
      enable = true;
      command = "${cfg.home.profileDirectory}/bin/ask-reason";
    };
  };
  stateOff = {
    enable = false;
    hook = {
      enable = false;
      command = null;
    };
  };

  pkg = pkgOf wslOn;
  unwrapped = pkg.unwrapped;

  cases = [
    {
      name = "all の WSL のマシンの home.packages に ask-reason の package が 1 つ入る (minimum でもホストが true を書けば入る)";
      ok = lib.length (pkgsOf wslAll) == 1 && lib.length (pkgsOf wslOn) == 1;
    }
    {
      name = "minimum の WSL・all の WSL でない Linux には入らず、WSL でない Linux でもホストが true を書けば入る";
      ok =
        pkgsOf wslMinimum == [ ]
        && pkgsOf linuxAll == [ ]
        && lib.length (pkgsOf linuxOptIn) == 1
        && !linuxAll.dotfiles.askReason.enable
        && wslAll.dotfiles.askReason.enable;
    }
    {
      name = "ASK_REASON_EXE の既定は Install-AskReason.ps1 の既定の置き場所の ask-reason.exe (wsl.windowsUserName か wsl.onePassword.windowsUserName)";
      ok =
        pkg != null
        && pkg.exePath == exeFor "alice"
        && (pkgOf wslAll).exePath == exeFor "alice"
        && (pkgOf wslAll1pName).exePath == exeFor "bob";
    }
    {
      name = "Windows のユーザー名の無い WSL と、WSL でない Linux の包みは ASK_REASON_EXE を足さない (exePath が null)";
      ok = (pkgOf wslNoName).exePath == null && (pkgOf linuxOptIn).exePath == null;
    }
    {
      name = "ask-reason.json は入るマシンで enable・hook.enable が true、hook.command が profile の bin の ask-reason";
      ok = lib.all (cfg: builtins.fromJSON (state cfg) == stateOn cfg) [
        wslAll
        wslOn
        wslNoName
        linuxOptIn
      ];
    }
    {
      name = "ask-reason.json は入らないマシンで enable・hook.enable が false、hook.command が null";
      ok = lib.all (cfg: builtins.fromJSON (state cfg) == stateOff) [
        wslMinimum
        linuxAll
      ];
    }
    {
      name = "ask-reason.json は改行で終わる";
      ok = lib.hasSuffix "\n" (state wslAll) && lib.hasSuffix "\n" (state linuxAll);
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
  buildChecks = pkgs.stdenv.hostPlatform.isLinux;
in
assert lib.assertMsg (failed == [ ])
  "ask-reason-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "ask-reason-state" { nativeBuildInputs = [ pkgs.jq ]; } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  ${lib.optionalString buildChecks ''
    profile=${wslOn.home.path}
    got=$(readlink -f "$profile/bin/ask-reason")
    if [[ $got != "$(readlink -f "${pkg}/bin/ask-reason")" ]]; then
      echo "ask-reason-state: 入るマシンの profile の bin/ask-reason が ${pkg} のものでなく $got" >&2
      exit 1
    fi
    if [[ -e ${wslMinimum.home.path}/bin/ask-reason ]]; then
      echo "ask-reason-state: 入らないマシンの profile に bin/ask-reason がある" >&2
      exit 1
    fi
    echo "ok   入るマシンの profile の bin/ask-reason はこの包みのもの。入らないマシンの profile には無い"

    home=$TMPDIR/h
    mkdir -p "$home"
    got=$(env -i PATH=/nonexistent HOME="$home" "$profile/bin/ask-reason" --version)
    if [[ $got != "ask-reason ${unwrapped.version}" ]]; then
      echo "ask-reason-state: profile の ask-reason --version が「ask-reason ${unwrapped.version}」でなく「$got」" >&2
      exit 1
    fi
    echo "ok   profile の ask-reason --version は、PATH が無くても pkgs/ask-reason の版を出す"

    # 包みが ask-reason に渡す環境は、ask-reason run -- <コマンド> が起こすコマンドにそのまま届く (規則に当たらないコマンドなので待たない。
    # この sandbox は WSL でないので窓は出ない)
    printenv=${pkgs.coreutils}/bin/printenv
    got=$(env -i PATH=/nonexistent HOME="$home" "$profile/bin/ask-reason" run --reason "試す" -- "$printenv" ASK_REASON_EXE 2>/dev/null)
    if [[ $got != ${lib.escapeShellArg (exeFor "alice")} ]]; then
      echo "ask-reason-state: 包みが既定の ASK_REASON_EXE を渡さない: 「$got」" >&2
      exit 1
    fi
    got=$(env -i PATH=/nonexistent HOME="$home" ASK_REASON_EXE=/x/ask-reason.exe "$profile/bin/ask-reason" run --reason "試す" -- "$printenv" ASK_REASON_EXE 2>/dev/null)
    if [[ $got != /x/ask-reason.exe ]]; then
      echo "ask-reason-state: 環境の ASK_REASON_EXE が包みの既定に勝たない: 「$got」" >&2
      exit 1
    fi
    rc=0
    got=$(env -i PATH=/nonexistent HOME="$home" ${linuxOptIn.home.path}/bin/ask-reason run --reason "試す" -- "$printenv" ASK_REASON_EXE 2>/dev/null) || rc=$?
    if [[ $rc == 0 ]] || [[ -n $got ]]; then
      echo "ask-reason-state: WSL でない Linux の包みが ASK_REASON_EXE を足した (rc=$rc): 「$got」" >&2
      exit 1
    fi
    echo "ok   包みは既定の ASK_REASON_EXE を渡し、環境の値が勝つ。WSL でない Linux の包みは足さない"

    rc=0
    got=$(env -i PATH=/nonexistent HOME="$home" "$profile/bin/ask-reason" run --reason "試す" -- "$printenv" ASK_REASON_LANG 2>/dev/null) || rc=$?
    if [[ $rc == 0 ]] || [[ -n $got ]]; then
      echo "ask-reason-state: 包みが ASK_REASON_LANG を決めた (rc=$rc): 「$got」" >&2
      exit 1
    fi
    echo "ok   包みは表示の言語を決めない (ASK_REASON_LANG を渡さない)"

    on_json=${pkgs.writeText "ask-reason-on.json" (state wslOn)}
    off_json=${pkgs.writeText "ask-reason-off.json" (state wslMinimum)}
    for script in ${../scripts/bootstrap-claude-hook.sh} ${../scripts/bootstrap-codex-hooks.sh} ${../scripts/bootstrap-agy-hooks.sh}; do
      filter=$(grep -oP "^  ask_hook=.\(jq -r '\K[^']+" "$script") || filter=""
      if [[ -z $filter ]]; then
        echo "ask-reason-state: $script に ask-reason.json を読む ask_hook= の行 (jq -r の式) が無い" >&2
        exit 1
      fi
      got_on=$(jq -r "$filter" "$on_json")
      got_off=$(jq -r "$filter" "$off_json")
      if [[ $got_on != ${lib.escapeShellArg "${wslOn.home.profileDirectory}/bin/ask-reason"} ]] || [[ -n $got_off ]]; then
        echo "ask-reason-state: $script の jq の式が、ask-reason.json から hook の command を読めない (入るマシン「$got_on」・入らないマシン「$got_off」)" >&2
        exit 1
      fi
    done
    echo "ok   setup の 3 つの bootstrap が ask-reason.json を読む jq の式は、この module が書いた ask-reason.json から hook の command を読む"
  ''}
  touch $out
''
