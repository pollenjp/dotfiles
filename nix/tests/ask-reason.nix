# ask-reason を使うマシン (dotfiles.askReason.enable) に入る ask-reason (home/modules/ask-reason.nix が pkgs/ask-reason を包んだもの) と、
# hook の入口と、hook の登録に要る値を知らせる ask-reason.json を確かめる。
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
#     - minimum の WSL のマシンと、all の WSL でない Linux のマシン (既定で off) には入らない。WSL でない Linux は、ホストが true を
#       書いても入らない
#     - 包みが既定にする ASK_REASON_EXE は、Install-AskReason.ps1 の既定の置き場所 (%LOCALAPPDATA%\Programs\ask-reason) の
#       ask-reason.exe を、wsl.windowsUserName (無ければ wsl.onePassword.windowsUserName) で組み立てた WSL のパス。WSL でない・Windows
#       のユーザー名が無いマシンは null (足さない)
#     - ask-reason.json は、入るマシンで enable と hook.enable が true、入らないマシンでどちらも false。hook.command はどちらも hook の
#       入口 (~/.local/share/dotfiles/hooks/ask-reason。off のマシンで、dotfiles が置いた hook だけを外すのに使う)。改行で終わる
#     - 入るマシンにだけ、入口を置く activation (writeBoundary の後。中身が違うときだけ、一時の名前に書いてから mv) がある
#     - 規則のファイル ~/.config/ask-reason/rules.json は、入るマシンに files/ask-reason/rules.json を置き、入らないマシンには置かない
#   ビルド時 (このランナーの system だけ。build するのは minimum のホストだけ。all の profile は道具が多く重い)
#     - 入るマシンの profile の bin/ask-reason は、この包みのもの。入らないマシンの profile に bin/ask-reason は無い
#     - profile の ask-reason --version は、呼ぶ側の PATH に何も無くても pkgs/ask-reason の版を出す
#     - 包みは、ask-reason が起こすコマンド (ask-reason run -- …) に、既定の ASK_REASON_EXE を渡す。環境に ASK_REASON_EXE があれば
#       そちらが勝つ
#     - 包みは表示の言語を決めない (ASK_REASON_LANG を渡さない)
#     - hook の入口は、ask-reason があればそれに替わり (引数と hook の入力を渡す: --version・理由の無い gh auth login を断る答え)、
#       無ければ hook の入力を読み捨てて何も出さずに 0 で終わる
#     - setup の bootstrap-{claude-hook,codex-hooks,agy-hooks}.sh が ask-reason.json を読む jq の式 (script の ask_on= と ask_mine= の行) は、
#       この module が書いた ask-reason.json から、入るマシンでは true と入口を、入らないマシンでは false と入口を読む (書く側と読む側の
#       欄の名前が揃っている)
#     - 置いた rules.json をこの版の ask-reason が読む: ask-reason rules が終了コード 0 で playwright-cli-attach を出し、hook claude は
#       理由の無い powershell -File '…\playwright-cli.ps1' attach --extension=chrome 等を ASK_REASON の書き方を添えて断り、当たらないコマンドには
#       何も返さない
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
  # WSL でない Linux で、ホストが true を書いたマシン (入らない)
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
  rulesJson = cfg: cfg.xdg.configFile."ask-reason/rules.json" or null;
  exeFor = user: "/mnt/c/Users/${user}/AppData/Local/Programs/ask-reason/ask-reason.exe";
  entryOf = cfg: "${cfg.home.homeDirectory}/.local/share/dotfiles/hooks/ask-reason";
  stateWith = e: cfg: {
    enable = e;
    hook = {
      enable = e;
      command = entryOf cfg;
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
      name = "minimum の WSL・all の WSL でない Linux には入らず、WSL でない Linux はホストが true を書いても入らない";
      ok =
        pkgsOf wslMinimum == [ ]
        && pkgsOf linuxAll == [ ]
        && pkgsOf linuxOptIn == [ ]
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
      name = "Windows のユーザー名の無い WSL の包みは ASK_REASON_EXE を足さない (exePath が null)";
      ok = (pkgOf wslNoName).exePath == null;
    }
    {
      name = "ask-reason.json は入るマシンで enable・hook.enable が true、hook.command が hook の入口";
      ok = lib.all (cfg: builtins.fromJSON (state cfg) == stateWith true cfg) [
        wslAll
        wslOn
        wslNoName
      ];
    }
    {
      name = "ask-reason.json は入らないマシンで enable・hook.enable が false、hook.command は hook の入口 (dotfiles が置いた hook を見分ける)";
      ok = lib.all (cfg: builtins.fromJSON (state cfg) == stateWith false cfg) [
        wslMinimum
        linuxAll
        linuxOptIn
      ];
    }
    {
      name = "入るマシンにだけ hook の入口を置く activation (writeBoundary の後。中身が違うときだけ一時の名前に書いてから mv) がある";
      ok =
        let
          a = wslOn.home.activation.askReasonHookEntry or null;
          # store のパスを含む文字は正規表現に渡せないので、比べる前に文脈を外す
          data = builtins.unsafeDiscardStringContext a.data;
        in
        a != null
        && a.after == [ "writeBoundary" ]
        && lib.hasInfix (lib.escapeShellArg (entryOf wslOn)) data
        && lib.hasInfix (builtins.unsafeDiscardStringContext "${pkg.hookEntryFile}") data
        && lib.hasInfix "mv -f" data
        && !(wslMinimum.home.activation ? askReasonHookEntry)
        && !(linuxOptIn.home.activation ? askReasonHookEntry);
    }
    {
      name = "ask-reason.json は改行で終わる";
      ok = lib.hasSuffix "\n" (state wslAll) && lib.hasSuffix "\n" (state linuxAll);
    }
    {
      name = "規則のファイル ~/.config/ask-reason/rules.json は入るマシンに files/ask-reason/rules.json を置き、入らないマシンには置かない";
      ok =
        lib.all
          (cfg: rulesJson cfg != null && "${(rulesJson cfg).source}" == "${../files/ask-reason/rules.json}")
          [
            wslAll
            wslOn
            wslNoName
          ]
        && lib.all (cfg: rulesJson cfg == null) [
          wslMinimum
          linuxAll
          linuxOptIn
        ];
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
    echo "ok   包みは既定の ASK_REASON_EXE を渡し、環境の値が勝つ"

    rc=0
    got=$(env -i PATH=/nonexistent HOME="$home" "$profile/bin/ask-reason" run --reason "試す" -- "$printenv" ASK_REASON_LANG 2>/dev/null) || rc=$?
    if [[ $rc == 0 ]] || [[ -n $got ]]; then
      echo "ask-reason-state: 包みが ASK_REASON_LANG を決めた (rc=$rc): 「$got」" >&2
      exit 1
    fi
    echo "ok   包みは表示の言語を決めない (ASK_REASON_LANG を渡さない)"

    # hook の入口: ask-reason が無ければ (このマシンの profile は sandbox に無い) hook の入力を読み捨てて何も出さずに 0 で終わる
    deny_input='{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_use_id":"t2","session_id":"s1","tool_input":{"command":"gh auth login --web"}}'
    rc=0
    got=$(env -i PATH=/nonexistent HOME="$home" ${pkg.hookEntryFile} hook claude <<<"$deny_input" 2>&1) || rc=$?
    if [[ $rc != 0 ]] || [[ -n $got ]]; then
      echo "ask-reason-state: ask-reason の無い hook の入口が 0 で何も出さずに終わらない (rc=$rc): 「$got」" >&2
      exit 1
    fi
    # ask-reason があれば、それに引数と hook の入力を渡して替わる
    entry=${pkg.mkHookEntry "${pkg}/bin/ask-reason"}
    got=$(env -i PATH=/nonexistent HOME="$home" "$entry" --version)
    if [[ $got != "ask-reason ${unwrapped.version}" ]]; then
      echo "ask-reason-state: hook の入口の --version が「ask-reason ${unwrapped.version}」でなく「$got」" >&2
      exit 1
    fi
    rc=0
    got=$(env -i PATH=/nonexistent HOME="$home" "$entry" hook claude <<<"$deny_input") || rc=$?
    if [[ $rc != 0 ]] || [[ $got != *'"permissionDecision":"deny"'* ]]; then
      echo "ask-reason-state: hook の入口が ask-reason に hook の入力を渡さない (rc=$rc): 「$got」" >&2
      exit 1
    fi
    echo "ok   hook の入口は、ask-reason があれば引数と入力を渡して替わり、無ければ入力を読み捨てて何も出さずに 0 で終わる"

    on_json=${pkgs.writeText "ask-reason-on.json" (state wslOn)}
    off_json=${pkgs.writeText "ask-reason-off.json" (state wslMinimum)}
    for script in ${../scripts/bootstrap-claude-hook.sh} ${../scripts/bootstrap-codex-hooks.sh} ${../scripts/bootstrap-agy-hooks.sh}; do
      on_filter=$(grep -oP "^  ask_on=.\(jq -r '\K[^']+" "$script") || on_filter=""
      mine_filter=$(grep -oP "^  ask_mine=.\(jq -r '\K[^']+" "$script") || mine_filter=""
      if [[ -z $on_filter ]] || [[ -z $mine_filter ]]; then
        echo "ask-reason-state: $script に ask-reason.json を読む ask_on= と ask_mine= の行 (jq -r の式) が無い" >&2
        exit 1
      fi
      got_on="$(jq -r "$on_filter" "$on_json") $(jq -r "$mine_filter" "$on_json")"
      got_off="$(jq -r "$on_filter" "$off_json") $(jq -r "$mine_filter" "$off_json")"
      if [[ $got_on != ${lib.escapeShellArg "true ${entryOf wslOn}"} ]] || [[ $got_off != ${lib.escapeShellArg "false ${entryOf wslMinimum}"} ]]; then
        echo "ask-reason-state: $script の jq の式が、ask-reason.json から on か と hook の入口を読めない (入るマシン「$got_on」・入らないマシン「$got_off」)" >&2
        exit 1
      fi
    done
    echo "ok   setup の 3 つの bootstrap が ask-reason.json を読む jq の式は、この module が書いた ask-reason.json から on か と hook の入口を読む"

    # 置いた rules.json を、この版の ask-reason rules と ask-reason hook claude が読む
    rules_home=$TMPDIR/h-rules
    mkdir -p "$rules_home/.config/ask-reason"
    cp ${(rulesJson wslOn).source} "$rules_home/.config/ask-reason/rules.json"
    rc=0
    got=$(env -i PATH=/nonexistent HOME="$rules_home" "$profile/bin/ask-reason" rules) || rc=$?
    if [[ $rc != 0 ]] || [[ $got != *playwright-cli-attach* ]]; then
      echo "ask-reason-state: ask-reason rules が 0 で playwright-cli-attach を出さない (rc=$rc): 「$got」" >&2
      exit 1
    fi
    for cmd in \
      "powershell -NoProfile -ExecutionPolicy Bypass -File 'C:\\path\\playwright-cli.ps1' attach --extension=chrome" \
      "playwright-cli attach --extension" \
      "npx @playwright/cli attach --extension=chrome"; do
      payload=$(jq -nc --arg cmd "$cmd" '{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_use_id":"t-pw","session_id":"s1","tool_input":{"command":$cmd}}')
      rc=0
      got=$(env -i PATH=/nonexistent HOME="$rules_home" "$profile/bin/ask-reason" hook claude <<<"$payload") || rc=$?
      if [[ $rc != 0 ]] || [[ $got != *'"permissionDecision":"deny"'* ]] || [[ $got != *ASK_REASON* ]]; then
        echo "ask-reason-state: rules.json で理由の無い「$cmd」を ASK_REASON の書き方を添えて断らない (rc=$rc): 「$got」" >&2
        exit 1
      fi
    done
    non_match=$(jq -nc --arg cmd "powershell -NoProfile -ExecutionPolicy Bypass -File 'C:\\path\\playwright-cli.ps1' snapshot" '{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_use_id":"t-pw-ok","session_id":"s1","tool_input":{"command":$cmd}}')
    rc=0
    got=$(env -i PATH=/nonexistent HOME="$rules_home" "$profile/bin/ask-reason" hook claude <<<"$non_match") || rc=$?
    if [[ $rc != 0 ]] || [[ -n $got ]]; then
      echo "ask-reason-state: 規則に当たらない playwright-cli snapshot に hook claude が答えを返した (rc=$rc): 「$got」" >&2
      exit 1
    fi
    echo "ok   置いた rules.json を ask-reason rules が playwright-cli-attach として認識し、hook claude が理由の無い attach --extension を断る"
  ''}
  touch $out
''
