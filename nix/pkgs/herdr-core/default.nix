# herdr-core (hc)。herdr-app の terminal と agent を持つ core で、herdr-app が SSH でつなぐ machine (server) の側にも要る
# (machine の terminal は remote の core が持つ。手元の core が SSH で remote の `herdr-core connect` を起動する)。
# Linux のホストへは home/modules/herdr-core.nix が入れ、Windows へは win/herdr-app/Install-HerdrApp.ps1 が入れる。
#
# nixpkgs の herdr-core は使わない (dotfiles の nixpkgs の固定にまだ無く、版も Windows の core とずれる)。公式の Linux 版
# (static-pie の単体の binary) を、Windows の core と同じ版で入れる。同じ版なら、Windows の herdr-app・hc が machine として
# つなぐときに写し直しを聞かれない。
#
# 版と sha256 は隣の releases.json (Windows の Install-HerdrApp.ps1 と CI の check-herdr-app-version.sh も読む 1 か所)。
# 配布物は https://releases.herdr.dev/core/<版>/herdr-core-<target>.tar.gz で、sha256 は公式の core/<版>/manifest.json の値と
# 同じ。tar の中身は最上位に herdr-core・LICENSE (Apache-2.0)・THIRD-PARTY-NOTICES だけ。bin/herdr-core と、その symlink の
# bin/hc を置く (公式の install.sh・`hc machine add --install` と同じ名前)。
#
# store に置いた core は、`hc update` が「nix のもの」として断る (実行ファイルの実体の置き場所に /nix/store/ を含む。herdr-core の
# client.rs の manager_of)。版は releases.json を上げる PR で、Windows と一緒に上げる (win/README.md の「固定した版を上げる」)。
#
# ## 立てたシェルに固有の env を外す包み
#
# bin/herdr-core (と、それへの symlink の bin/hc) は、本物 (libexec/herdr-core/herdr-core) を起こす前に、hc の子に写したくない
# env (starterVars) を外す包み (makeWrapper) にする。hc の core は、立てた hc の process の env を写して動き (Linux では systemd
# の user の transient unit。hc --skill の「Programs get the login session's environment」)、hc の子は core の env で起きるので、
# core を立てたシェルに固有の値が、立て直すまで全部の子に付く。入口で外せば、どこから core が立っても漏れない。
#
#   herdrPaneVars      旧 herdr (TUI) の pane の印。herdr の pane で打った最初の hc (WSL を立ち上げ直した後の hc ls や、pane の
#                      中の hc server restart --fresh) から core が立つと、HERDR_ENV=1 などが hc の子に漏れ、旧 herdr を相手に
#                      する道具 (前の dotfiles の hook・claude-skills の ticket.sh) が古い herdr を呼んでいた (claude-skills の spec の
#                      §1「漏れていたもの」)。旧 herdr はやめたが、前に旧 herdr の pane から立てた core が残る間の守りとして外し続ける
#   misePerDirVars     mise が対話のシェルの cwd ごとに入れる値のうち、子の repo の固定より勝つもの。RUSTUP_TOOLCHAIN は mise の
#                      全体の rust (bootstrap-mise.sh) が入れ、rustup はそれを repo の rust-toolchain.toml より上に置くので、対話の
#                      シェルから立てた core の子が claude-skills の worktree で cargo を打つと、CI と違う版で動く
#
# hc は HERDR_RELEASES_URL (Windows の取得元のフィード) などの HERDR_* も読むので、prefix でまとめず名前で外す。本物の実体は store の
# 中のままなので、`hc update` は今までどおり断り、`hc machine add --install` が写す「今の build」(本物の exe) と、core が自分を起こし
# 直すときの exe も本物のまま。名前で振る舞いは変わらない (どの名前で起こしても hc の CLI) が、argv[0] は包みに渡された名前を継ぐ。
# mise の go の GOROOT や Claude Code の会話の CLAUDECODE なども対話のシェル・会話に固有だが、ここでは外さない (core は login の環境で
# 立て直す。nix/README.md の「hc の core の env と hc の子の PATH」)。
#
# ## GitHub を gh の資格情報 (HTTPS) で通す組 (gitConfig)
#
# 引数 gitConfig (lib/git-via-gh.nix の形の { k, v } の並び) を渡すと、包みは本物を起こす前に、その組を GIT_CONFIG_KEY_<n> /
# GIT_CONFIG_VALUE_<n> で env に足す。home/modules/herdr-core.nix が dotfiles.agents.gitViaGh.enable のときだけ lib/git-via-gh.nix を渡す。
# Claude の会話の env (settings.json) の組は hc exec・hc run の子に付かない (子は Claude の env ではなく core の env で起きる) ので、
# core の env にも入れて、hc の子が打つ素の git (fetch・push など) も、remote が git@github.com: のままの repo で SSH (1Password の確認の窓)
# に出ないようにする。
#
#   - 入口の包みで足すので、core がどこから立っても (SSH 先の `herdr-core connect`・手元の WSL の `wsl.exe … bash -lc`・対話のシェルの
#     最初の hc) core の env に入る。hc の client (hc exec・hc ls など) の process にも付くが、client は GitHub へ出ない
#   - 前から GIT_CONFIG_COUNT がある (Claude の会話から core を立てたなど) なら後ろへ連番で足し、同じ組 (名前も値も同じ) が既にあれば
#     足さない (core の端末の中で core を立て直しても、組が重ならない)
#   - 署名の設定 (commit.gpgsign など) は入れない。core が立てる端末にはユーザーが自分で開く shell も入るので、ユーザーの commit の署名を
#     変えない (無署名にするのは Claude の会話の env と agy・codex の包みだけ)
#   - 空の並び (既定) なら包みは前と同じ (同じ store path)
#
# ## hc が login の環境を取り込むときの組 (login-git-config)
#
# hc 0.1.23 から、止まった core を暗黙に起こすとき (hc ls・hc run・herdr-core connect など。`hc server start`・`restart --fresh` の
# ほか) は、呼んだ process の env を捨て、HOME・SHELL・HC_SESSION などの決まった名前だけを種にアカウントの shell の login 環境を
# 取り込み (`$SHELL -l -c '…; "$HC_LOGIN_CAPTURE" --hc-dump-login-env'`)、それで core を立てる (herdr-core の platform/unix_login.rs)。
# 包みが足した GIT_CONFIG_* は種に入らないので、上の組だけでは core の env に入らない (0.1.22 までと、明示の起動では入る)。
#
#   - gitConfig を渡すと $out/libexec/herdr-core/login-git-config を置く。包みと同じ組を足した GIT_CONFIG_* を、sh か fish の形で
#     出す (後ろ半分は隣の login-git-config.bash)。home/modules/herdr-core.nix が、~/.profile (bash・sh の login) と config.fish の
#     login の初期化から、HC_LOGIN_CAPTURE があるときだけ読ませる。hc の取り込みの shell のほかの login のシェルには足さない
#   - HC_LOGIN_CAPTURE は hc が取り込みの shell にだけ渡す内部の名前で、取り込んだ env からは hc が外す (端末には付かない)。名前が
#     変わると黙って組が落ちるので、installCheck が本物の binary にその名前があるかを見る (版を上げる PR の CI で落ちる)
#   - 明示の起動や SSH の取り込み (呼んだ env を種にする形) では、種に包みの組が既にあるので、同じ組は重ねない
{
  lib,
  stdenvNoCC,
  fetchurl,
  makeWrapper,
  fish,
  gitConfig ? [ ],
  prAssignee ? null,
}:

let
  releases = lib.importJSON ./releases.json;
  inherit (releases.core) version;
  # 旧 herdr (TUI) が pane に入れる env。claude-skills の spec §7.4 の 6 (pjp child new が子の claude から外すもの) と、
  # herdr の session の名前 (HERDR_SESSION)・pane を開いた dir (HERDR_STARTUP_CWD。herdr 0.9.5 の pane が持つ)
  herdrPaneVars = [
    "HERDR_ENV"
    "HERDR_PANE_ID"
    "HERDR_TAB_ID"
    "HERDR_WORKSPACE_ID"
    "HERDR_SOCKET_PATH"
    "HERDR_BIN_PATH"
    "HERDR_SESSION"
    "HERDR_STARTUP_CWD"
  ];
  # mise が対話のシェルに入れ、子の repo の固定 (rust-toolchain.toml) より勝つ値 (冒頭の「立てたシェルに固有の env を外す包み」)
  misePerDirVars = [ "RUSTUP_TOOLCHAIN" ];
  starterVars = herdrPaneVars ++ misePerDirVars;
  # gitConfig の組を env に足す包みの shell (冒頭の「GitHub を gh の資格情報 (HTTPS) で通す組」)。makeWrapper の --run で、本物を
  # exec する直前に流す (包みは bash -e)
  gitConfigRun = ''
    _hc_git_n=0
    if [[ ''${GIT_CONFIG_COUNT-} =~ ^(0|[1-9][0-9]*)$ ]]; then _hc_git_n=$GIT_CONFIG_COUNT; fi
    _hc_git_add() {
      local i k v
      for ((i = 0; i < _hc_git_n; i++)); do
        k=GIT_CONFIG_KEY_$i
        v=GIT_CONFIG_VALUE_$i
        if [[ ''${!k-} == "$1" && ''${!v-} == "$2" ]]; then return 0; fi
      done
      export "GIT_CONFIG_KEY_$_hc_git_n=$1" "GIT_CONFIG_VALUE_$_hc_git_n=$2"
      _hc_git_n=$((_hc_git_n + 1))
    }
    ${lib.concatMapStrings (
      e: "_hc_git_add ${lib.escapeShellArg e.k} ${lib.escapeShellArg e.v}\n"
    ) gitConfig}
    export GIT_CONFIG_COUNT=$_hc_git_n
    unset -f _hc_git_add
    unset _hc_git_n
  '';
  # installCheck が照らす、組を offset から足した env の行 (GIT_CONFIG_KEY_<n>=… と GIT_CONFIG_VALUE_<n>=…)
  gitConfigLines =
    offset:
    lib.concatLists (
      lib.imap0 (i: e: [
        "GIT_CONFIG_KEY_${toString (i + offset)}=${e.k}"
        "GIT_CONFIG_VALUE_${toString (i + offset)}=${e.v}"
      ]) gitConfig
    );
  gitConfigCount = builtins.length gitConfig;
  # system → 配布物の target (releases.json の core.sha256 の名前。公式の manifest の targets の名前と同じ)
  targets = {
    x86_64-linux = "linux-x86_64";
    aarch64-linux = "linux-aarch64";
  };
  system = stdenvNoCC.hostPlatform.system;
  target = targets.${system} or (throw "herdr-core ${version}: ${system} には入れない (Linux だけ)");
in
stdenvNoCC.mkDerivation {
  pname = "herdr-core";
  inherit version;

  src = fetchurl {
    url = "https://releases.herdr.dev/core/${version}/herdr-core-${target}.tar.gz";
    sha256 = releases.core.sha256.${target};
  };

  # tar の中身はディレクトリを持たず最上位に並ぶので、展開した場所をそのまま使う
  sourceRoot = ".";

  nativeBuildInputs = [ makeWrapper ];

  # 静的リンク (static-pie) の binary を、そのまま置く
  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;
  dontPatchELF = true;

  installPhase = ''
    runHook preInstall

    install -Dm755 herdr-core $out/libexec/herdr-core/herdr-core
    makeWrapper $out/libexec/herdr-core/herdr-core $out/bin/herdr-core --inherit-argv0 \
      ${lib.concatMapStringsSep " " (v: "--unset ${v}") starterVars}${
        lib.optionalString (gitConfig != [ ]) " --run ${lib.escapeShellArg gitConfigRun}"
      }${
        lib.optionalString (prAssignee != null) " --set PJP_PR_ASSIGNEE ${lib.escapeShellArg prAssignee}"
      }
    ln -s herdr-core $out/bin/hc
    ${lib.optionalString (gitConfig != [ ]) ''
      # hc が login の環境を取り込むときの組 (冒頭の「hc が login の環境を取り込むときの組」)
      {
        printf '#!%s\nset -eu\n' ${lib.escapeShellArg stdenvNoCC.shell}
        printf '%s\n' ${lib.escapeShellArg gitConfigRun}
        cat ${./login-git-config.bash}
      } >$out/libexec/herdr-core/login-git-config
      chmod 755 $out/libexec/herdr-core/login-git-config
    ''}
    install -Dm644 LICENSE $out/share/doc/herdr-core/LICENSE
    install -Dm644 THIRD-PARTY-NOTICES $out/share/doc/herdr-core/THIRD-PARTY-NOTICES

    runHook postInstall
  '';

  # 版を照らし、包みが starterVars を外して本物を起こし、ほかの env (hc が読む HERDR_RELEASES_URL も) を残すことを確かめる。
  # env を見るのは、本物の代わりに env を出す script を起こす同じ形の包み (本物は env を出す口を持たないので、包みの起こす先だけを
  # 差し替えて見る。coreutils の env は argv[0] で振る舞いを決める 1 つの binary なので、包みが argv[0] を継ぐと起きない。script を挟む)
  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck

    for name in herdr-core hc; do
      actual=$(HOME=$TMPDIR $out/bin/$name --version)
      echo "$name --version: $actual"
      [[ $actual == "hc ${version}" ]]
    done

    printf '#!%s\nexec env\n' "$(command -v bash)" >"$TMPDIR/print-env"
    chmod +x "$TMPDIR/print-env"
    sed "s|$out/libexec/herdr-core/herdr-core|$TMPDIR/print-env|" $out/bin/herdr-core >"$TMPDIR/env-wrapper"
    chmod +x "$TMPDIR/env-wrapper"
    got=$(env ${
      lib.concatMapStringsSep " " (v: "${v}=leaked") starterVars
    } HC_KEEP=kept HERDR_RELEASES_URL=kept "$TMPDIR/env-wrapper")
    for v in ${lib.concatStringsSep " " starterVars}; do
      if [[ $'\n'"$got"$'\n' == *$'\n'"$v="* ]]; then
        echo "包みが $v を外していない" >&2
        exit 1
      fi
    done
    for kept in HC_KEEP HERDR_RELEASES_URL; do
      if [[ $'\n'"$got"$'\n' != *$'\n'"$kept=kept"$'\n'* ]]; then
        echo "包みが $kept まで外した" >&2
        exit 1
      fi
    done
    echo "包みは ${lib.concatStringsSep "・" starterVars} を外し、ほかの env (HERDR_RELEASES_URL も) は残す"${
      lib.optionalString (prAssignee != null) ''

        if [[ $'\n'"$got"$'\n' != *$'\n'"PJP_PR_ASSIGNEE=${prAssignee}"$'\n'* ]]; then
          echo "包みが PJP_PR_ASSIGNEE=${prAssignee} を渡していない" >&2
          exit 1
        fi
        echo "包みは PJP_PR_ASSIGNEE=${prAssignee} を渡す"
      ''
    }${
      lib.optionalString (gitConfig != [ ]) ''

        # gitConfig の組を足す (冒頭の「GitHub を gh の資格情報 (HTTPS) で通す組」)
        has() { [[ $'\n'"$1"$'\n' == *$'\n'"$2"$'\n'* ]]; }
        expect() {
          local got=$1 what=$2 line
          shift 2
          for line in "$@"; do
            if ! has "$got" "$line"; then
              echo "包みの組 ($what): $line が無い" >&2
              exit 1
            fi
          done
        }
        got=$(env -u GIT_CONFIG_COUNT "$TMPDIR/env-wrapper")
        expect "$got" "組の無い env には 0 から足す" ${
          lib.escapeShellArgs ([ "GIT_CONFIG_COUNT=${toString gitConfigCount}" ] ++ gitConfigLines 0)
        }
        got=$(env GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=commit.gpgsign GIT_CONFIG_VALUE_0=false \
          GIT_CONFIG_KEY_1=tag.gpgsign GIT_CONFIG_VALUE_1=false "$TMPDIR/env-wrapper")
        expect "$got" "前からある組の後ろへ連番で足す" ${
          lib.escapeShellArgs (
            [
              "GIT_CONFIG_COUNT=${toString (gitConfigCount + 2)}"
              "GIT_CONFIG_KEY_0=commit.gpgsign"
              "GIT_CONFIG_VALUE_1=false"
            ]
            ++ gitConfigLines 2
          )
        }
        got=$(env GIT_CONFIG_COUNT=${toString gitConfigCount} ${lib.escapeShellArgs (gitConfigLines 0)} "$TMPDIR/env-wrapper")
        expect "$got" "同じ組が既にあれば足さない" "GIT_CONFIG_COUNT=${toString gitConfigCount}"
        if has "$got" "GIT_CONFIG_KEY_${toString gitConfigCount}=${(builtins.head gitConfig).k}"; then
          echo "包みの組: 同じ組を二重に足した" >&2
          exit 1
        fi
        echo "包みは gitConfig の ${toString gitConfigCount} 組を GIT_CONFIG_* の後ろへ足し、同じ組は重ねない"

        # hc が login の環境を取り込むときの組 (冒頭の「hc が login の環境を取り込むときの組」)。hc が取り込みの shell に渡す名前が
        # 本物の binary に残っているか (消えると login-git-config が黙って効かなくなる)
        if ! grep -qaF HC_LOGIN_CAPTURE $out/libexec/herdr-core/herdr-core; then
          echo "本物の binary に HC_LOGIN_CAPTURE が無い (hc が login の環境を取り込む形が変わった。home/modules/herdr-core.nix の login の組が効かない)" >&2
          exit 1
        fi
        echo "本物の binary に HC_LOGIN_CAPTURE がある"
        lgc=$out/libexec/herdr-core/login-git-config
        # sh の形を POSIX の sh として eval し、fish の形を fish で source して、env を出す
        via_sh() { env -i PATH="$PATH" "$@" bash --posix -c 'eval "$("$1" sh)"; env' _ "$lgc"; }
        via_fish() { env -i PATH="$PATH" HOME="$TMPDIR" "$@" ${lib.getExe fish} --no-config -c '$argv[1] fish | source; env' "$lgc"; }
        for shell in sh fish; do
          got=$("via_$shell")
          expect "$got" "login-git-config $shell: 組の無い env には 0 から足す" ${
            lib.escapeShellArgs ([ "GIT_CONFIG_COUNT=${toString gitConfigCount}" ] ++ gitConfigLines 0)
          }
          got=$("via_$shell" GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=x.y "GIT_CONFIG_VALUE_0=it's a \\ b")
          expect "$got" "login-git-config $shell: 前からある組 (' と \\ を含む値) は残し、後ろへ連番で足す" ${
            lib.escapeShellArgs (
              [
                "GIT_CONFIG_COUNT=${toString (gitConfigCount + 1)}"
                "GIT_CONFIG_KEY_0=x.y"
                "GIT_CONFIG_VALUE_0=it's a \\ b"
              ]
              ++ gitConfigLines 1
            )
          }
          got=$("via_$shell" GIT_CONFIG_COUNT=${toString gitConfigCount} ${lib.escapeShellArgs (gitConfigLines 0)})
          expect "$got" "login-git-config $shell: 同じ組が既にあれば足さない" "GIT_CONFIG_COUNT=${toString gitConfigCount}"
        done
        if "$lgc" >/dev/null 2>&1; then
          echo "login-git-config: 引数が無いのに 0 で終わった" >&2
          exit 1
        fi
        echo "login-git-config は sh と fish の形で同じ組を出し、前からある組を残して同じ組は重ねない"
      ''
    }

    runHook postInstallCheck
  '';

  # home の評価のテスト (tests/herdr-core.nix) が、gitViaGh.enable・prAssignee の値が渡ったかを見る
  passthru = { inherit gitConfig prAssignee; };

  meta = {
    description = "herdr-core (hc): herdr-app の terminal と agent を持つ core (releases.herdr.dev の build 済みの binary)";
    homepage = "https://github.com/herdrdev/herdr-core";
    license = lib.licenses.asl20;
    platforms = builtins.attrNames targets;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    mainProgram = "hc";
  };
}
