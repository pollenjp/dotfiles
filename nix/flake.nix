# dotfiles の flake の入口。登録簿 (型と sandbox) の homeConfigurations と、ローカル flake が呼ぶ lib (mkHome・
# privateHosts・前の雛形が呼ぶ hostsWith)・checks・packages・apps・formatter・devShells を出す。
{
  description = "pollenjp dotfiles managed by Nix home-manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    home-manager = {
      url = "github:nix-community/home-manager";
      # nixpkgs と home-manager のリリース不一致は home-manager の最頻破壊要因なので
      # 必ず follows で揃える
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # nixpkgs の猶予の一部 (nixpkgs から) の例外 (release-age.nix の exceptions.fromNixpkgs) の package を取る
    # nixpkgs (ADR 032)。pin は flake-lock-age.sh が決める: 効いている項目があれば、その最も新しい date の日の
    # 終わりまでの公開、無ければ nixpkgs と同じ revision (取ってくるものを増やさない)。lib/release-age.nix は、
    # 消し時を過ぎていない項目があるときだけこれを読む。
    nixpkgs-exceptions.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs =
    {
      self,
      nixpkgs,
      home-manager,
      ...
    }@inputs:
    let
      inherit (nixpkgs) lib;

      # x86_64-darwin (Intel Mac) は含めない。
      # nixpkgs 26.11 でサポートが打ち切られており、評価時点で
      # "Nixpkgs 26.11 has dropped support for x86_64-darwin." で落ちる。
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forAllSystems = lib.genAttrs systems;

      # dotfiles の Semantic Versioning の版番号 (リポジトリ直下の VERSION と一致させる)
      version = import ./lib/version.nix;

      # nixpkgs の猶予の例外 (release-age.nix) を、system ごとの overlay と消し時の警告にしたもの (ADR 032)。
      # mkHome が home の pkgs に当てる。
      releaseAge = import ./lib/release-age.nix { inherit lib inputs; };
      mkHome = import ./lib/mk-home.nix { inherit inputs releaseAge version; };

      # 登録簿 (hosts/default.nix) を、全ホスト共通の追加 module を挟んで組み立てる。
      #
      # 本体は空で呼ぶ (homeConfigurations = hostsWith [ ])。前の雛形 (ADR 007〜026) のローカル flake
      # (~/dotfiles/flake.nix) は、「このマシンだけの設定」(local) を **登録簿のホストにも** 当てるために
      #
      #   homeConfigurations = dotfiles.lib.hostsWith [ local ] // { ... };
      #
      # と呼ぶ。今の雛形は local を持たず、dotfiles.homeConfigurations を重ねるだけ (ADR 027) だが、まだ移して
      # いない PC が評価できるように残す (全 PC が今の雛形へ移ったら消せる)。mkHome の modules に前置するので、
      # 登録簿側の定義と同じ優先度になる。同じ option を両方が定義したら "conflicting definition values" で落ちる。
      hostsWith =
        extraModules:
        import ./hosts {
          mkHome = args: mkHome (args // { modules = extraModules ++ (args.modules or [ ]); });
        };

      # dotfiles-private の nix/ (ローカル flake の path: の入力。flake = false) の hosts/*.nix から、
      # 登録した PC のホストを組み立てる (ADR 026)。本体は dotfiles-private を input に持たないので
      # 自分では呼ばず、ローカル flake の雛形が
      #
      #   homeConfigurations = dotfiles.homeConfigurations // dotfiles.lib.privateHosts dotfiles-private // { ... };
      #
      # と呼ぶ。素の mkHome で組む (ファイルがその PC の値の全部を持つ。前の雛形の local も当たらない)。
      # dotfiles-private の nix/shared/*.nix の module は、登録した全ホストの modules の前に足す (ADR 030)。
      privateHosts = import ./lib/private-hosts.nix { inherit lib mkHome; };

      # ホストの要約 (設定グループ・道具の on/off と、その値がどこで決まったか。ADR 057・093・109)。mkHome が組み立てたホストに
      # hostSummary として足す。ここの組は、dotfiles-private の docs/hosts/ に書くファイル (files。private-host.sh summaries が
      # hostSummaryFiles で呼ぶ) と nix/groups.md (groupsDoc) を作るのに使う
      hostSummary = import ./lib/host-summary { inherit lib; };

      # dotfiles-private の win/hosts/*.toml (Windows の runner が読むホストの値) を読む。名前 → TOML の中身 (lib/windows-hosts.nix)
      windowsHosts = import ./lib/windows-hosts.nix { inherit lib; };

      # dotfiles-private の docs/hosts/ に書くファイルの全部 (path の組)。privateNix は dotfiles-private の nix/ (privateHosts と同じ)、
      # winHostsDir は dotfiles-private の win/hosts/ (無ければ空の dir)。private-host.sh summaries が nix eval --write-to で書き出す
      hostSummaryFiles =
        privateNix: winHostsDir:
        hostSummary.files {
          hosts = privateHosts privateNix;
          winHosts = windowsHosts winHostsDir;
          inherit windowsGroups;
        };

      # nix/groups.md の中身。表 (lib/groups.nix) と、作り物のホスト (lib/group-examples.nix) の要約から作る。どの system でも同じ
      # 文になるので x86_64-linux で評価する。古いかは checks の groups-doc が見る
      groupsDoc =
        let
          examples = import ./lib/group-examples.nix { inherit mkHome; };
          example = name: title: {
            inherit title;
            head = name;
            inherit (examples.${name}.hostSummary) data;
          };
        in
        hostSummary.groupsDoc {
          examples = [
            (example "minimum" "minimum (グループの既定のまま。WSL)")
            (example "minimum-claude" "minimum に Claude Code だけを足したホスト (`claude.enable = true`。WSL)")
            (example "almost-wsl" "almost (WSL。Linux の道具は all と同じ)")
            (example "all-wsl" "all (WSL)")
            (example "all-linux" "all (WSL でない Linux)")
          ];
        };

      # win/runner/groups.json (生成物) の中身。グループごとの道具の既定 (グループに入るか) を、表 (lib/groups.nix) から作る。Windows の
      # runner が、ホストの値 (dotfiles-private の win/hosts/*.toml) に書いていない道具の既定を引くのに使う (dotfiles-private の
      # docs/adr/060_win_runner_core_*)。ホストを評価せずに表から作るのは、runner は Nix の環境の switch (WSL か・Linux か) を
      # 持たず、all では runner が読む道具が全部 on であってほしいため (ADR 109)。flake からは win/ が見えないので、古いかは CI の lint が
      # 見る。出し直すのは dotfiles の root で `nix eval --raw ./nix#lib.windowsGroupsJson > win/runner/groups.json`
      windowsGroupsJson = builtins.toJSON windowsGroups + "\n";
      # その中身 (attrset)。ホストの要約の Windows のホストのページ (hostSummaryFiles) も、書いていない道具の既定をここから引く
      windowsGroups =
        let
          table = import ./lib/groups.nix;
        in
        {
          version = 4;
          # ホストの値に group を書かなかったときのグループ (options.nix の dotfiles.group の既定)
          default = "minimum";
          # 道具の表 (tools) と、Windows の runner だけが読む道具 (runnerOnlyTools。Nix の option が無い。ADR 111) の両方
          groups = lib.genAttrs table.groupNames (group: {
            tools = builtins.listToAttrs (
              map (t: lib.nameValuePair t.key (table.inGroup group t)) (table.tools ++ table.runnerOnlyTools)
            );
          });
          # runner の止める条件 (runner の道具 → 要る runner の道具の並び。名前の順)。on の道具の要る道具が off なら、runner はホストの値を
          # 読むときに止める (終了コード 2)。Nix の requires は入れない (Nix は「効かない (既定も off)」、runner は「ホストの値の誤り」で
          # 意味が違う)。requiresWhy は同じ組のわけ (止める文に出す)。どちらも lib/groups.nix の runnerDeps から作る (dotfiles-private の ADR 124)
          requires = lib.mapAttrs (_: builtins.attrNames) table.runnerDeps;
          requiresWhy = table.runnerDeps;
          # runner の「いずれか 1 つ以上が on」の止める条件 (runner の道具 → [ { tools = [...]; why = "..."; } ])。
          # 3 agent 横断 (Claude Code・Antigravity・Codex) の依存 (lib/groups.nix の runnerDepsAny)
          requiresAny = table.runnerDepsAny;
          # skill の依存 (skill → { windows = [...]; linux = [...]; })。runner は windows の並びを読み、どれかが off のホストでは、その skill を
          # 一覧に出さない (lib/groups.nix の skills)
          skills = table.skills;
        };
    in
    {
      homeConfigurations = hostsWith [ ];

      # 登録簿に載せないマシン用の入口。
      #
      # flake は git の**追跡済みファイル**しか見ないので、リポジトリ内に
      # gitignore したホスト定義を置いても評価されない。代わりにリポジトリの外へ
      # 自分用の flake を置き、そこからこれを呼ぶ:
      #
      #   inputs.dotfiles.url = "path:<本体>/nix";
      #   outputs = { dotfiles, ... }: {
      #     homeConfigurations = dotfiles.homeConfigurations // {
      #       tmp = dotfiles.lib.mkHome { username = "…"; system = "x86_64-linux"; devTracker.enable = true; };
      #     };
      #   };
      #
      # 詳細は README 「登録簿に載せずにマシンを足す」を参照 (雛形は scripts/setup-local-flake.sh)。
      # privateHosts は dotfiles-private に登録したホストを読む入口 (README「dotfiles-private に登録したホスト」)。
      # hostsWith は前の雛形が呼ぶので残している (上)。
      lib = {
        inherit
          version
          mkHome
          hostsWith
          privateHosts
          hostSummary
          windowsHosts
          hostSummaryFiles
          groupsDoc
          windowsGroups
          windowsGroupsJson
          ;
      };

      # `nix flake check` は homeConfigurations を評価しない (well-known output ではない)。
      # activationPackage を checks へ再エクスポートして初めて検証対象になる。
      # 各 system には、その system 向けの設定だけを載せる。
      #
      # home 以外に、nix/pkgs/ の道具の unittest も載せる (Linux だけ)。トレーサの BPF と
      # systemd の unit は root とカーネルが要るので、ここで確かめるのは純粋な部分
      # (記録の組み立て・整形・Windows と Linux の対の取り方) だけ (ADR 012)。
      #
      # nix/tests/ のテストも載せる。何を確かめるかは各テストの先頭の「## 確かめること」にだけ書き、
      # ここには写さない (README の「テスト」)。
      #   <名前>.test.sh   bash・jq・git だけのサンドボックスで、確かめる script を渡して流す
      #                    (scriptTest。Linux だけ。unittest と揃える)。ほかの道具が要るもの・script の
      #                    ほかに渡すものがあるものは、その check の上に理由を書いて組む
      #   <名前>.test.mjs  node で流す (Linux だけ)
      #   <名前>.nix       home の設定が作るもの。評価時に assert するので全 system (ビルドして
      #                    確かめる項目は、その system のランナーだけ)
      #
      # Go の道具 (pjp-who-is-asking・pjp-google-ime) の unittest は、package を doCheck = true に戻して build し、go test を流す
      # (package の build では流さない)。静的解析は CI の go (scripts/check-go.sh) が見る。
      checks = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          googleIme = pkgs.callPackage ./pkgs/pjp-google-ime { };
          whoIsAsking = pkgs.callPackage ./pkgs/pjp-who-is-asking { };
          ghqPull = pkgs.callPackage ./pkgs/pjp-ghq-pull { };
          agentSelector = pkgs.callPackage ./pkgs/agent-selector { };
          # ハブと子の道具 (pjp hub・child・mark・pack・render・mq・agent) と入口 pjp (pkgs/pjp-tools。dotfiles-private の ADR 124)
          pjpTools = pkgs.callPackage ./pkgs/pjp-tools { };
          # skill と共通指示の render (pjp-render だけ)。下の試験の PATH に置く
          pjpRender = pkgs.callPackage ./pkgs/pjp-tools { crate = "pjp-render"; };
          # WSL の op (1Password CLI の wrapper。自作の OSS の op-reason を Release の版と SHA-256 で固定したもの)。配布物は Linux だけ
          opReason = pkgs.callPackage ./pkgs/op-reason { };
          unittest =
            name:
            pkgs.runCommand "${name}-unittest" { nativeBuildInputs = [ pkgs.python3 ]; } ''
              cd ${./pkgs + "/${name}"}
              PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -v -p 'test_*.py'
              touch $out
            '';
          # pjp-render も PATH に置く (nix/scripts/agent-render.sh は、自分の source が分からず nix も無いサンドボックスでは PATH の pjp-render を起こす)
          scriptTest =
            name: target:
            pkgs.runCommand "${name}-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                  pjpRender
                ];
              }
              ''
                bash ${./tests + "/${name}.test.sh"} ${target}
                touch $out
              '';
          # home の設定 (modules) から作った ~/.local/state/dotfiles/claude-footer-links.json (footer の規則。cc-page の規則の
          # port を埋めたもの)。規則を当てる node の試験に渡す。Claude Code 一式は minimum に入らないので足す
          footerLinksJson =
            modules:
            pkgs.writeText "claude-footer-links.json"
              (mkHome {
                username = "tester";
                inherit system modules;
                claude.enable = true;
              }).config.home.file.".local/state/dotfiles/claude-footer-links.json".text;
        in
        lib.mapAttrs' (name: cfg: lib.nameValuePair "home-${name}" cfg.activationPackage) (
          lib.filterAttrs (_: cfg: cfg.pkgs.stdenv.hostPlatform.system == system) self.homeConfigurations
        )
        # 登録簿は型と sandbox だけ (実機は dotfiles-private。ADR 027) なので、WSL・1Password・
        # exeExecTrace・mtuGuard を入れた作り物のホストを build する (前は登録簿の実機が受け持っていた。ADR 012)。homeConfigurations には出さない
        # (setup の一覧に出さない・--host で選ばせない)。macOS のランナーで x86_64-linux を build しないよう、
        # x86_64-linux の checks にだけ置く
        // lib.optionalAttrs (system == "x86_64-linux") {
          home-wsl-example =
            (mkHome {
              username = "user";
              system = "x86_64-linux";
              wsl = {
                enable = true;
                windowsUserName = "user";
                exeExecTrace.enable = true;
                mtuGuard.enable = true;
              };
              onePassword.enable = true;
            }).activationPackage;
          # setup-local-flake.sh --initial がローカル flake に差し込む初期用のホスト initial (SSH 鍵も gh のログインもまだの、
          # 新しい WSL の PC) を、差し込む塊と同じ fixture で build する (評価の確かめは local-flake-initial-state)
          home-wsl-initial-example =
            (import ./tests/fixtures/local-flake-initial/initial.nix { dotfiles.lib = { inherit mkHome; }; })
            .initial.activationPackage;
          # 設定グループの作り物のホスト (lib/group-examples.nix) を build する (ADR 109): minimum (WSL) と、all の 2 つ
          # (WSL・WSL でない Linux。道具が全部 on でも、環境が合わない道具で止まらない)。minimum に入らない道具のものが
          # 入らないこと・入るものの並びが fixture と同じことは group-minimum-state が評価で見る
          home-group-minimum-example =
            (import ./lib/group-examples.nix { inherit mkHome; }).minimum.activationPackage;
          home-group-all-wsl-example =
            (import ./lib/group-examples.nix { inherit mkHome; }).all-wsl.activationPackage;
          home-group-all-linux-example =
            (import ./lib/group-examples.nix { inherit mkHome; }).all-linux.activationPackage;
          group-minimum-state = import ./tests/group-minimum.nix { inherit lib pkgs mkHome; };
          min-version-state = import ./tests/min-version.nix {
            inherit
              lib
              pkgs
              mkHome
              version
              ;
          };
          # nix/groups.md (生成物) が lib.groupsDoc と同じか。違えば出し直すコマンドを出して落ちる
          groups-doc =
            pkgs.runCommand "groups-doc"
              {
                nativeBuildInputs = [ pkgs.diffutils ];
                passAsFile = [ "want" ];
                want = groupsDoc;
              }
              ''
                if ! diff -u ${./groups.md} "$wantPath"; then
                  echo "nix/groups.md が古い (nix/lib/groups.nix・host-summary/・option の既定が変わった)。dotfiles の root で出し直す:" >&2
                  echo "  nix eval --raw ./nix#lib.groupsDoc > nix/groups.md" >&2
                  exit 1
                fi
                touch $out
              '';
        }
        // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          pjp-exe-exec-trace-unittest = unittest "pjp-exe-exec-trace";
          # package を doCheck = true に戻したもの。build の中で go test を流す
          pjp-who-is-asking-unittest = whoIsAsking.overrideAttrs { doCheck = true; };
          pjp-wsl-mtu-guard-test = scriptTest "pjp-wsl-mtu-guard" ./pkgs/pjp-wsl-mtu-guard/pjp-wsl-mtu-guard.sh;
          # 見張りは iproute2 (Linux だけ) を使うので、unit を作る評価も Linux でだけ確かめる
          wsl-mtu-guard-state = import ./tests/wsl-mtu-guard.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          pjp-wsl-xdg-open-test = scriptTest "pjp-wsl-xdg-open" ./pkgs/pjp-wsl-xdg-open/pjp-wsl-xdg-open.sh;
          wsl-xdg-open-state = import ./tests/wsl-xdg-open.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          # WSL の op は自作の OSS の op-reason (pkgs/op-reason)。wrapper・launcher・記録・補完の動きは op-reason の repo の
          # テスト (CI) が確かめるので、ここでは流さない。dotfiles が包んだものは op-reason-state、op を呼ぶ道具との組み合わせは
          # pjp-op-env-test・pjp-op-ref-test の後半、Claude の hook は op-reason-guard-test が見る
          bootstrap-claude-env-test = scriptTest "bootstrap-claude-env" ./scripts/bootstrap-claude-env.sh;
          bootstrap-claude-footer-links-test = scriptTest "bootstrap-claude-footer-links" ./scripts/bootstrap-claude-footer-links.sh;
          # repo の model-settings.json (Windows の runner も読む) を書いた結果も見るので、2 つ目の引数に渡す
          bootstrap-claude-model-settings-test =
            pkgs.runCommand "bootstrap-claude-model-settings-test" { nativeBuildInputs = [ pkgs.jq ]; }
              ''
                bash ${./tests/bootstrap-claude-model-settings.test.sh} \
                  ${./scripts/bootstrap-claude-model-settings.sh} ${./files/claude/model-settings.json}
                touch $out
              '';
          # Claude Code は footer-links.json の正規表現を JavaScript の RegExp で読むので、
          # 同じ RegExp で確かめられる node で流す。cc-page の規則は port を home の設定で埋めるので、
          # home から作った JSON を、既定の port (7777) と 7780 の 2 通りで渡す
          claude-footer-links-test =
            pkgs.runCommand "claude-footer-links-test" { nativeBuildInputs = [ pkgs.nodejs ]; }
              ''
                node ${./tests/claude-footer-links.test.mjs} ${footerLinksJson [ ]} 7777
                node ${./tests/claude-footer-links.test.mjs} ${
                  footerLinksJson [ { dotfiles.ccPages.port = 7780; } ]
                } 7780
                touch $out
              '';
          # footer から溢れるリンクを cc-pages の会話のトップページに残す Stop フック (files/claude/hooks/footer-links-archive.*)。
          # 本体は footer と同じ規則を当てるので、上と同じく home から作った規則を 2 通りの port で渡す。入口の
          # footer-links-archive.sh も本物の node で通すので、hooks の dir を丸ごと渡す。node はこの試験の中だけで使い、
          # home の閉包には入れない (hook は PATH の mise の node を使う)
          footer-links-archive-test =
            pkgs.runCommand "footer-links-archive-test" { nativeBuildInputs = [ pkgs.nodejs ]; }
              ''
                node ${./tests/footer-links-archive.test.mjs} ${./files/claude/hooks} ${footerLinksJson [ ]} 7777
                node ${./tests/footer-links-archive.test.mjs} ${./files/claude/hooks} ${
                  footerLinksJson [ { dotfiles.ccPages.port = 7780; } ]
                } 7780
                touch $out
              '';
          footer-links-archive-gate-test = scriptTest "footer-links-archive-gate" ./files/claude/hooks/footer-links-archive.sh;
          # ホストの要約の HTML 版の図を描く JS (lib/host-summary/page.js) の、並び・配置・囲みを node で確かめる (ADR 093)。作り物の
          # ホスト (tests/fixtures/host-summary) から作ったページの組を JSON にして渡す。ブラウザの見た目は PR を出す前に撮って見る
          host-summary-page-test =
            pkgs.runCommand "host-summary-page-test"
              {
                nativeBuildInputs = [ pkgs.nodejs ];
                passAsFile = [ "pages" ];
                pages = builtins.toJSON (
                  hostSummaryFiles ./tests/fixtures/host-summary ./tests/fixtures/host-summary/win-hosts
                );
              }
              ''
                node ${./tests/host-summary-page.test.mjs} ${./lib/host-summary/page.js} "$pagesPath"
                touch $out
              '';
          # status line (files/claude/statusline-command.sh) は 📄top の port を home の設定で埋めるので、home から作った
          # script (既定の port 7777) を渡す
          statusline-command-test = scriptTest "statusline-command" (
            pkgs.writeText "statusline-command.sh"
              (mkHome {
                username = "tester";
                inherit system;
                claude.enable = true;
              }).config.home.file.".claude/statusline-command.sh".text
          );
          setup-post-notes-test = scriptTest "setup-post-notes" ./scripts;
          setup-self-update-clones-test = scriptTest "setup-self-update-clones" ./scripts;
          setup-self-update-dist-ready-test = scriptTest "setup-self-update-dist-ready" ./scripts;
          setup-applied-state-test = scriptTest "setup-applied-state" ./scripts;
          verify-test = scriptTest "verify" ./scripts/verify.sh;
          # flake.lock・flake.nix・設定 (release-age.nix) を本物の nix eval で読むので、nix を足して流す
          # (store は使わない。テストの nix の包みが --store dummy:// を付ける)。新しく作った lock を git の追跡に
          # 入れるケースのために git も足す
          flake-lock-age-test =
            pkgs.runCommand "flake-lock-age-test"
              {
                nativeBuildInputs = [
                  pkgs.nix
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/flake-lock-age.test.sh} ${./scripts/flake-lock-age.sh}
                touch $out
              '';
          # sbomnix の退き先を選ぶ順を確かめる。flake.lock を本物の nix eval で読み (上と同じく store は使わない)、
          # 前の pin を本物の git の履歴からたどるので、nix・git・jq (偽の nix build が lock を読む) を足して流す
          closure-scan-test =
            pkgs.runCommand "closure-scan-test"
              {
                nativeBuildInputs = [
                  pkgs.nix
                  pkgs.git
                  pkgs.jq
                ];
              }
              ''
                bash ${./tests/closure-scan.test.sh} ${./scripts/closure-scan.sh}
                touch $out
              '';
          # script 1 本ではなく scripts/ を丸ごと渡す (warn() を持つ script を全部見る)
          warn-helpers-test = scriptTest "warn-helpers" ./scripts;
          # これも scripts/ を丸ごと渡す (git_github() を持つ script を全部見る)
          git-github-helpers-test = scriptTest "git-github-helpers" ./scripts;
          check-winget-version-test = scriptTest "check-winget-version" ./scripts/check-winget-version.sh;
          check-gcloud-version-test = scriptTest "check-gcloud-version" ./scripts/check-gcloud-version.sh;
          check-herdr-app-installers-test = scriptTest "check-herdr-app-installers" ./scripts/check-herdr-app-installers.sh;
          check-herdr-app-version-test = scriptTest "check-herdr-app-version" ./scripts/check-herdr-app-version.sh;
          check-codex-version-test = scriptTest "check-codex-version" ./scripts/check-codex-version.sh;
          # SHASUMS256.txt の署名を本物の gpg (試験の使い捨ての鍵で書く) と gpgv で確かめるので、gnupg を足して流す
          check-claude-code-version-test =
            pkgs.runCommand "check-claude-code-version-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.gnupg
                ];
              }
              ''
                bash ${./tests/check-claude-code-version.test.sh} ${./scripts/check-claude-code-version.sh}
                touch $out
              '';
          # osv-scanner は偽物 (ネットワークに出ない)。git の repo を作って git ls-files を本物の git で流す
          check-cargo-lock-vulns-test = scriptTest "check-cargo-lock-vulns" ./scripts/check-cargo-lock-vulns.sh;
          check-test-headers-test = scriptTest "check-test-headers" ./scripts/check-test-headers.sh;
          check-go-test = scriptTest "check-go" ./scripts/check-go.sh;
          check-skill-dir-refs-test = scriptTest "check-skill-dir-refs" ./scripts/check-skill-dir-refs.sh;
          # skill pjp-dotfiles-apply-all の scripts/ を渡す (target.sh と detached-apply.sh)。動いている setup を ps で見て、
          # setup を setsid で切り離すので、procps と util-linux を足して流す
          pjp-dotfiles-apply-all-test =
            pkgs.runCommand "pjp-dotfiles-apply-all-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.procps
                  pkgs.util-linux
                ];
              }
              ''
                bash ${./tests/pjp-dotfiles-apply-all.test.sh} ${./files/claude/skills/pjp-dotfiles-apply-all/scripts}
                touch $out
              '';
          # scripts/ と、前の雛形 (ADR 026 の版) の heredoc の原文 (fixtures/local-flake-migrate) を渡す (今の雛形へ移すケース)
          local-flake-migrate-test =
            pkgs.runCommand "local-flake-migrate-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/local-flake-migrate.test.sh} ${./scripts} ${./tests/fixtures/local-flake-migrate}
                touch $out
              '';
          # scripts/ を丸ごと渡す (private_dir() を持つ bootstrap-*.sh と本文を比べる)
          private-host-test = scriptTest "private-host" ./scripts;
          # setup.sh と、その隣の private-host.sh を使う
          setup-host-test = scriptTest "setup-host" ./scripts;
          setup-system-units-test = scriptTest "setup-system-units" ./scripts;
          # 手順 linger (systemd の linger)。setup.sh を写した checkout に偽の sudo・loginctl を置く
          setup-linger-test = scriptTest "setup-linger" ./scripts;
          # 設定グループで off の道具の手順を飛ばす・グループの 1 行。setup.sh を写した checkout に偽の bootstrap を置く
          setup-tools-test = scriptTest "setup-tools" ./scripts;
          # 雛形の tmp の例 (fixtures/local-flake-tmp/tmp.nix) も渡し、雛形の本文と同じかを見る (評価は local-flake-tmp-state)。
          # --initial が差し込む初期用のホスト initial の塊 (fixtures/local-flake-initial/initial.nix) も同じく渡す
          # (評価は local-flake-initial-state)
          setup-local-flake-test =
            pkgs.runCommand "setup-local-flake-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/setup-local-flake.test.sh} ${./scripts} ${./tests/fixtures/local-flake-tmp/tmp.nix} \
                  ${./tests/fixtures/local-flake-initial/initial.nix}
                touch $out
              '';
          # check-test-grep-q.sh は shfmt の構文木を jq で読むので、shfmt を足して流す
          check-test-grep-q-test =
            pkgs.runCommand "check-test-grep-q-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.shfmt
                ];
              }
              ''
                bash ${./tests/check-test-grep-q.test.sh} ${./scripts/check-test-grep-q.sh}
                touch $out
              '';
          # check-claude-frontmatter.sh は frontmatter を yq (mikefarah/yq) で YAML として読むので、yq-go を足して流す
          check-claude-frontmatter-test =
            pkgs.runCommand "check-claude-frontmatter-test"
              {
                nativeBuildInputs = [
                  pkgs.yq-go
                  pjpRender
                ];
              }
              ''
                bash ${./tests/check-claude-frontmatter.test.sh} ${./scripts/check-claude-frontmatter.sh} ${./scripts/agent-render.sh}
                touch $out
              '';
          agent-render-test = scriptTest "agent-render" ./scripts/agent-render.sh;
          # 隣の check-winget-version.sh・check-herdr-app-version.sh を呼ぶ script だが、テストは script を写した場所に偽物を置く
          windows-pin-updates-test = scriptTest "windows-pin-updates" ./scripts/windows-pin-updates.sh;
          video-offer-nudge-test = scriptTest "video-offer-nudge" ./files/claude/hooks/video-offer-nudge.sh;
          run-through-nudge-test = scriptTest "run-through-nudge" ./files/claude/hooks/run-through-nudge.sh;
          ssh-agent-notice-test = scriptTest "ssh-agent-notice" ./files/claude/hooks/ssh-agent-notice.sh;
          op-reason-guard-test = scriptTest "op-reason-guard" ./files/claude/hooks/op-reason-guard.sh;
          xref-guard-test = scriptTest "xref-guard" ./files/claude/hooks/xref-guard.sh;
          public-vocab-guard-test = scriptTest "public-vocab-guard" ./files/claude/hooks/public-vocab-guard.sh;
          install-iac-guard-test = scriptTest "install-iac-guard" ./files/claude/hooks/install-iac-guard.sh;
          # install-iac-guard.sh と public-vocab-guard.sh が xref-guard.sh から写した lexer の本文が同じか。hooks/ を丸ごと渡す
          hook-lexer-copy-test = scriptTest "hook-lexer-copy" ./files/claude/hooks;
          gist-guard-test = scriptTest "gist-guard" ./files/claude/hooks/gist-guard.sh;
          # Bash の hook の入口。隣の hook を source するので、hooks/ を丸ごと渡す
          bash-hooks-test = scriptTest "bash-hooks" ./files/claude/hooks;
          # 同じ入口を Antigravity と Codex CLI の hook として流す。直し方 (agy-hooks.sh・codex-hooks.sh) と登録の script も要るので、files と scripts を渡す
          agent-hooks-test =
            pkgs.runCommand "agent-hooks-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                  pkgs.procps # 切った hook の下のプロセスが残っていないことを ps で見る
                ];
              }
              ''
                mkdir -p nix/files
                ln -s ${./files/claude} nix/files/claude
                ln -s ${./files/agy} nix/files/agy
                ln -s ${./files/codex} nix/files/codex
                ln -s ${./scripts} nix/scripts
                bash ${./tests/agent-hooks.test.sh} nix/files
                touch $out
              '';
          # 3 エージェント × 2 OS パリティ宣言マトリクス (tests/agent-parity-matrix.toml) のスキーマ整合と、
          # Linux 側の実物 (files/・scripts/・home/modules/・lib/・pjp-render) との双方向照合
          agent-parity-matrix-test =
            let
              src = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./tests/agent-parity-matrix.toml
                  ./files/claude/hooks
                  ./files/agy/hooks
                  ./files/codex/hooks
                  ./scripts
                  ./home/modules/agy.nix
                  ./home/modules/codex.nix
                  ./lib/agent-render.nix
                  ./pkgs/pjp-tools/crates/pjp-render/src/skill.rs
                  ./pkgs/pjp-tools/crates/pjp-render/src/agy.rs
                ];
              };
            in
            pkgs.runCommand "agent-parity-matrix-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.yq-go
                ];
              }
              ''
                bash ${./tests/agent-parity-matrix.test.sh} ${src}
                touch $out
              '';
          docs-guard-test = scriptTest "docs-guard" ./files/claude/hooks/docs-guard.sh;
          pr-assignee-nudge-test = scriptTest "pr-assignee-nudge" ./files/claude/hooks/pr-assignee-nudge.sh;
          lang-nudge-test = scriptTest "lang-nudge" ./files/claude/hooks/lang-nudge.sh;
          ntn-auth-nudge-test = scriptTest "ntn-auth-nudge" ./files/claude/hooks/ntn-auth-nudge.sh;
          bootstrap-claude-hook-test = scriptTest "bootstrap-claude-hook" ./scripts/bootstrap-claude-hook.sh;
          agy-pretool-adapter-test =
            pkgs.runCommand "agy-pretool-adapter-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/agy-pretool-adapter.test.sh} ${./files/agy/hooks} ${./files/claude/hooks}
                touch $out
              '';
          agy-nudge-adapter-test =
            pkgs.runCommand "agy-nudge-adapter-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/agy-nudge-adapter.test.sh} ${./files/agy/hooks} ${./files/claude/hooks}
                touch $out
              '';
          bootstrap-agy-skills-test = scriptTest "bootstrap-agy-skills" ./scripts;
          bootstrap-agent-skills-test = scriptTest "bootstrap-agent-skills" ./scripts;
          bootstrap-agy-hooks-test = scriptTest "bootstrap-agy-hooks" ./scripts/bootstrap-agy-hooks.sh;
          bootstrap-agy-keybindings-test = scriptTest "bootstrap-agy-keybindings" ./scripts/bootstrap-agy-keybindings.sh;
          bootstrap-agy-settings-test = scriptTest "bootstrap-agy-settings" ./scripts/bootstrap-agy-settings.sh;
          bootstrap-herdr-app-test = scriptTest "bootstrap-herdr-app" ./scripts/bootstrap-herdr-app.sh;
          codex-pretool-adapter-test =
            pkgs.runCommand "codex-pretool-adapter-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/codex-pretool-adapter.test.sh} ${./files/codex/hooks} ${./files/claude/hooks}
                touch $out
              '';
          codex-nudge-adapter-test =
            pkgs.runCommand "codex-nudge-adapter-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/codex-nudge-adapter.test.sh} ${./files/codex/hooks} ${./files/claude/hooks}
                touch $out
              '';
          bootstrap-codex-skills-test = scriptTest "bootstrap-codex-skills" ./scripts;
          bootstrap-codex-hooks-test = scriptTest "bootstrap-codex-hooks" ./scripts/bootstrap-codex-hooks.sh;
          bootstrap-codex-config-test =
            pkgs.runCommand "bootstrap-codex-config-test" { nativeBuildInputs = [ pkgs.python3 ]; }
              ''
                bash ${./tests/bootstrap-codex-config.test.sh} ${./scripts/bootstrap-codex-config.sh}
                touch $out
              '';
          bootstrap-path-shadow-test = scriptTest "bootstrap-path-shadow" ./scripts/bootstrap-path-shadow.sh;
          pjp-google-ime-unittest = googleIme.overrideAttrs { doCheck = true; };
          bootstrap-dotfiles-private-test = scriptTest "bootstrap-dotfiles-private" ./scripts/bootstrap-dotfiles-private.sh;
          bootstrap-cc-pages-test = scriptTest "bootstrap-cc-pages" ./scripts/bootstrap-cc-pages.sh;
          bootstrap-claude-skills-test = scriptTest "bootstrap-claude-skills" ./scripts;
          # setup.sh の手順の並び (bootstrap-claude-skills の後) も見るので、scripts/ を丸ごと渡す
          bootstrap-claude-skill-overrides-test = scriptTest "bootstrap-claude-skill-overrides" ./scripts;
          # setup.sh の手順の並び (order 60) も見るので、scripts/ を丸ごと渡す
          bootstrap-claude-mq-trust-test = scriptTest "bootstrap-claude-mq-trust" ./scripts;
          bootstrap-claude-plugins-test = scriptTest "bootstrap-claude-plugins" ./scripts/bootstrap-claude-plugins.sh;
          # script は自分のいる checkout の cursor-agent の宣言の雛形を読むので、雛形も渡す (テストがケースの checkout に置く)
          bootstrap-mise-test =
            pkgs.runCommand "bootstrap-mise-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                ];
              }
              ''
                bash ${./tests/bootstrap-mise.test.sh} ${./scripts/bootstrap-mise.sh} ${./files/mise/conf.d/cursor-agent.toml}
                touch $out
              '';
          bootstrap-ntn-test = scriptTest "bootstrap-ntn" ./scripts/bootstrap-ntn.sh;
          bootstrap-notion-tokens-test = scriptTest "bootstrap-notion-tokens" ./scripts/bootstrap-notion-tokens.sh;
          # settings.json に合わせる値の 1 か所 (nix/files/t3-code/managed-settings.json。Windows の runner と共有) も渡す
          bootstrap-t3-code-test =
            pkgs.runCommand "bootstrap-t3-code-test" { nativeBuildInputs = [ pkgs.jq ]; }
              ''
                bash ${./tests/bootstrap-t3-code.test.sh} ${./scripts/bootstrap-t3-code.sh} ${./files/t3-code/managed-settings.json}
                touch $out
              '';
          # setup.sh の手順の並び (bootstrap-mise・bootstrap-claude-skills の後) も見るので、scripts/ を丸ごと渡す
          bootstrap-pjp-test = scriptTest "bootstrap-pjp" ./scripts;
          # script が読む正本 (pjp-tools の crate の assets/child-rules.md) と、この flake の pjp も渡し、配って衝突を解くまでを本物で通す
          bootstrap-child-rules-test =
            let
              src = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./scripts
                  ./pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md
                ];
              };
            in
            pkgs.runCommand "bootstrap-child-rules-test" { nativeBuildInputs = [ pkgs.git ]; } ''
              bash ${./tests/bootstrap-child-rules.test.sh} ${src} ${pjpTools}/bin \
                '${lib.concatStringsSep "|" (import ./lib/groups.nix).skills.pjp-hc-child.linux}'
              touch $out
            '';
          bootstrap-ssh-config-test = scriptTest "bootstrap-ssh-config" ./scripts/bootstrap-ssh-config.sh;
          # script が読む既定テンプレート (pjp-tools の crate の assets/user-mq.toml) と setup.sh の並びを見るため scripts/ も渡す
          bootstrap-mq-config-test =
            let
              src = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./scripts
                  ./pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml
                ];
              };
            in
            pkgs.runCommand "bootstrap-mq-config-test" { } ''
              bash ${./tests/bootstrap-mq-config.test.sh} ${src}
              touch $out
            '';
          # repo の dotfiles.txt も渡し、警告なしに欄へ入ることを確かめる
          bootstrap-local-env-test = pkgs.runCommand "bootstrap-local-env-test" { } ''
            bash ${./tests/bootstrap-local-env.test.sh} ${./scripts/bootstrap-local-env.sh} ${./pjp-env/dotfiles.txt}
            touch $out
          '';
          # agent-selector の呼び口 (pkgs/agent-selector/shell/ の bash と fish の function agent-selector。選んだ行を history に入れて
          # から打つ) を、偽の selector と、擬似端末の上の本物の selector (この package) で流す。fish と、擬似端末を作る python3 が要る
          agent-selector-history-test =
            pkgs.runCommand "agent-selector-history-test"
              {
                nativeBuildInputs = [
                  pkgs.fish
                  pkgs.python3
                ];
              }
              ''
                bash ${./tests/agent-selector-history.test.sh} ${./pkgs/agent-selector/shell/agent-selector.sh} \
                  ${./pkgs/agent-selector/shell/agent-selector.fish} ${lib.getExe agentSelector}
                touch $out
              '';
          # 主に包む前の script を流す。runtimeInputs の fzf が PATH の先頭に来ると、テストが置く
          # 書き留め役の fzf が隠れるため。包んだ後の package は fzf を使わない --list だけを見る
          pjp-pr-diff-test =
            pkgs.runCommand "pjp-pr-diff-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.git
                  pkgs.fzf
                ];
              }
              ''
                bash ${./tests/pjp-pr-diff.test.sh} ${./pkgs/pjp-pr-diff/pjp-pr-diff.sh} \
                  ${lib.getExe (pkgs.callPackage ./pkgs/pjp-pr-diff { })}
                touch $out
              '';
          # .env の op:// の参照を 1 回の op で解いて program を起こす pjp-op-env (pkgs/pjp-op-env) を、偽の op・vault・program で
          # 流す。後半は本物の op-reason (pkgs/op-reason の WSL の実行ファイル) を偽の op-reason.exe・op.exe・wslpath で通し、
          # lock に flock (util-linux) を使う。値が execve の argv に載らないことを strace で見る
          pjp-op-env-test =
            pkgs.runCommand "pjp-op-env-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.util-linux
                  pkgs.strace
                ];
              }
              ''
                bash ${./tests/pjp-op-env.test.sh} ${./pkgs/pjp-op-env/pjp-op-env.sh} ${opReason}/bin/op-reason
                touch $out
              '';
          # アカウントを足す管理のコマンド claude-account と launcher claude-<名前> (pkgs/claude-account) を、一時の HOME・偽の
          # claude・偽の op で流す。profileBin は試験のための値 (add が張る link の先として見るだけで、そこに実物は無い)。add と
          # setup の両方が流す bootstrap-claude-accounts.sh と、launcher が .claude.json に初めての画面を済ませた印を入れるときの
          # 見本 (Linux と Windows の launcher で共有する仕様) も渡す
          claude-account-test =
            let
              profileBin = "/claude-account-test/profile/bin";
            in
            pkgs.runCommand "claude-account-test"
              {
                nativeBuildInputs = [ pkgs.jq ];
              }
              ''
                bash ${./tests/claude-account.test.sh} ${
                  pkgs.callPackage ./pkgs/claude-account {
                    defaults = [
                      "personal"
                      "work"
                    ];
                    inherit profileBin;
                  }
                } ${profileBin} ${./scripts/bootstrap-claude-accounts.sh} ${
                  # 既定に t3 を足したもの (T3 Code を入れるホスト。t3 は宣言で token にできない。home/modules/claude.nix)
                  pkgs.callPackage ./pkgs/claude-account {
                    defaults = [
                      "personal"
                      "work"
                      "t3"
                    ];
                    blockedDefaults = [ "t3" ];
                    inherit profileBin;
                  }
                } ${
                  # 素の claude を token で起こすホストのもの (dotfiles.claude.tokens.default の宣言がある。home/modules/claude.nix)
                  pkgs.callPackage ./pkgs/claude-account {
                    defaults = [
                      "personal"
                      "work"
                    ];
                    inherit profileBin;
                    bareToken = true;
                  }
                } ${
                  # 既定の personal を token のアカウントにするホストのもの (dotfiles.claude.tokens.personal の宣言がある。home/modules/claude.nix)
                  pkgs.callPackage ./pkgs/claude-account {
                    defaults = [
                      "personal"
                      "work"
                    ];
                    inherit profileBin;
                    tokenDefaults = [ "personal" ];
                  }
                } ${./tests/fixtures/claude-onboarding/cases.json}
                touch $out
              '';
          # 1Password の名前の参照を ID の参照に直す pjp-op-ref (pkgs/pjp-op-ref) を、偽の op と偽の項目 (op item get --format json
          # の形) で流す。後半は本物の op-reason (pkgs/op-reason の WSL の実行ファイル) を偽の op-reason.exe・op.exe・wslpath で
          # 通し、lock に flock (util-linux) を使う。値が execve の argv に載らないことを strace で見る
          pjp-op-ref-test =
            pkgs.runCommand "pjp-op-ref-test"
              {
                nativeBuildInputs = [
                  pkgs.jq
                  pkgs.util-linux
                  pkgs.strace
                ];
              }
              ''
                bash ${./tests/pjp-op-ref.test.sh} ${./pkgs/pjp-op-ref/pjp-op-ref.sh} ${opReason}/bin/op-reason
                touch $out
              '';
          # 包んだ後の package を渡す (-c で付ける組は、Nix が lib/git-via-gh.nix から書き込む)
          git-gh-test = scriptTest "git-gh" (lib.getExe (pkgs.callPackage ./pkgs/git-gh { }));
          # herdr-core (pkgs/herdr-core) の package そのもの。公式の Linux 版を releases.json の sha256 で落とし、build の
          # installCheck が `herdr-core --version`・`hc --version` を版と照らし、包みが core を立てたシェルに固有の env (旧 herdr の
          # pane の印・RUSTUP_TOOLCHAIN) を外して、ほかの env (hc が読む HERDR_RELEASES_URL も) を残すことを確かめる。配布物は Linux だけ
          herdr-core-test = pkgs.callPackage ./pkgs/herdr-core { };
          # gitViaGh.enable のホストの包み (lib/git-via-gh.nix の組を core の env に足す)。installCheck が、組の無い env には 0 から足し、
          # 前からある GIT_CONFIG_* の後ろへ連番で足し、同じ組は重ねないことを確かめる。hc が login の環境を取り込むときの名前
          # HC_LOGIN_CAPTURE が本物の binary にあるかと、その取り込みで組を出す login-git-config の sh・fish の形も見る
          herdr-core-git-via-gh-test = pkgs.callPackage ./pkgs/herdr-core {
            gitConfig = import ./lib/git-via-gh.nix;
          };
          # herdr-app (pkgs/herdr-app) の package そのもの。公式の Linux 版を releases.json の sha256 で落とし、autoPatchelfHook の後に
          # installCheck が `herdr-app --version` を版と照らし、RUNPATH に dlopen で読むライブラリがあり、包みが HERDR_RELEASES_URL を
          # 固定した版だけのフィードにすることを確かめる (窓は開かない)。配布物は Linux だけ
          herdr-app-test = pkgs.callPackage ./pkgs/herdr-app { };
          # T3 Code の配布物を落とし、runtime の形を見る (起こすのは build の sandbox では無理。nix/pkgs/t3-code の冒頭)
          t3-code-test = pkgs.callPackage ./pkgs/t3-code { };
          # pjp-ghq-pull の cargo fmt --check と cargo clippy --all-targets -- -D warnings。package と同じ vendor した
          # crate で流す (buildPhase を差し替え、test と install はしない)。指摘は system によらないので Linux だけ
          pjp-ghq-pull-lint = ghqPull.overrideAttrs (old: {
            pname = "pjp-ghq-pull-lint";
            nativeBuildInputs = old.nativeBuildInputs ++ [
              pkgs.clippy
              pkgs.rustfmt
            ];
            buildPhase = ''
              runHook preBuild
              cargo fmt --check
              cargo clippy --all-targets --offline -- -D warnings
              runHook postBuild
            '';
            doCheck = false;
            installPhase = ''
              touch $out
            '';
          });
          # agent-selector の cargo fmt --check と cargo clippy --all-targets -- -D warnings (pjp-ghq-pull-lint と同じ形)。
          # Windows の側 (cfg(windows) の起こし方) の clippy は CI の win-runner が windows-latest で流す
          agent-selector-lint = agentSelector.overrideAttrs (old: {
            pname = "agent-selector-lint";
            nativeBuildInputs = old.nativeBuildInputs ++ [
              pkgs.clippy
              pkgs.rustfmt
            ];
            buildPhase = ''
              runHook preBuild
              cargo fmt --check
              cargo clippy --all-targets --offline -- -D warnings
              runHook postBuild
            '';
            doCheck = false;
            installPhase = ''
              touch $out
            '';
          });
        }
        // {
          # pjp-ghq-pull の package を doCheck = true に戻したもの。build の中で cargo test を流す (package は PC の build を軽くする
          # ため試験を外しているので、試験はここだけで流れる。何を確かめるかは pkgs/pjp-ghq-pull/tests/*.rs の先頭)。macOS
          # (aarch64-darwin) でも build と test を通すので全 system
          pjp-ghq-pull-test = ghqPull.overrideAttrs { doCheck = true; };
          # agent-selector (c・cs・a・x) の package を doCheck = true に戻したもの。build の中で cargo test を流す (試験はここだけで
          # 流れる。何を確かめるかは pkgs/agent-selector/tests/*.rs の先頭)。macOS (aarch64-darwin) でも build と test を通すので全 system
          agent-selector-test = agentSelector.overrideAttrs { doCheck = true; };
          # ハブと子の道具の workspace の cargo fmt --check と cargo clippy --workspace --all-targets -- -D warnings (agent-selector-lint と
          # 同じ形)
          pjp-tools-lint = pjpTools.overrideAttrs (old: {
            pname = "pjp-tools-lint";
            nativeBuildInputs = old.nativeBuildInputs ++ [
              pkgs.clippy
              pkgs.rustfmt
            ];
            buildPhase = ''
              runHook preBuild
              (cd pkgs/pjp-tools && cargo fmt --all --check && cargo clippy --workspace --all-targets --offline -- -D warnings)
              runHook postBuild
            '';
            doCheck = false;
            installPhase = ''
              touch $out
            '';
          });
          # ハブと子の道具の package を doCheck = true に戻したもの。build の中で cargo test を流す (試験はここだけで流れる。
          # 何を確かめるかは各 crate の試験の先頭)。全 system
          pjp-tools-test = pjpTools.overrideAttrs { doCheck = true; };
          # ntn (pkgs/ntn) の package そのもの。build の installCheck が `ntn --version` を版と照らす。配布物は system
          # ごとに違うので、macOS (aarch64-darwin) でも build する (全 system)
          ntn-test = pkgs.callPackage ./pkgs/ntn { };
          # Codex CLI (pkgs/codex) の package そのもの。GitHub の release の codex-package を releases.json の sha256 で落とし、build の
          # installCheck が `codex --version` と package の形 (codex-package.json の版と target・同梱の rg) を照らす。配布物は system
          # ごとに違うので、macOS (aarch64-darwin) でも build する (全 system)
          codex-test = pkgs.callPackage ./pkgs/codex { };
          # Claude Code (pkgs/claude-code) の package そのもの。GitHub の release の tar.gz を releases.json の sha256 で落とし、build の
          # installCheck が `claude --version` と、包みが自動更新を止めること (claude doctor) を照らす。配布物は system ごとに違うので、
          # macOS (aarch64-darwin) でも build する (全 system)
          claude-code-test = pkgs.callPackage ./pkgs/claude-code { };
          # superpowers の skill (pkgs/superpowers) の package そのもの。build の中で、zip の comment の commit と skill の名前を
          # release.json と照らす (agy・Codex に張るもの)。全 system
          superpowers-skills-test = pkgs.callPackage ./pkgs/superpowers { };
          claude-env-state = import ./tests/claude-env.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-footer-links-state = import ./tests/claude-footer-links.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-footer-links-archive-state = import ./tests/claude-footer-links-archive.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-statusline-state = import ./tests/claude-statusline.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          git-gh-aliases-state = import ./tests/git-gh-aliases.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-hc-skill = import ./tests/claude-hc-skill.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-hub-skills = import ./tests/claude-hub-skills.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-notion-state = import ./tests/claude-notion.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-notion-tokens-state = import ./tests/claude-notion-tokens.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-tokens-state = import ./tests/claude-tokens.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          github-tokens-state = import ./tests/github-tokens.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          mq-worker-state = import ./tests/mq-worker.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          pr-assignee-state = import ./tests/pr-assignee.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-video-offer-state = import ./tests/claude-video-offer.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-heavy-jobs-state = import ./tests/claude-heavy-jobs.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-ssh-agent-notice-state = import ./tests/claude-ssh-agent-notice.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-bash-hooks-state = import ./tests/claude-bash-hooks.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-xref-guard-state = import ./tests/claude-xref-guard.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-public-vocab-guard-state = import ./tests/claude-public-vocab-guard.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-install-iac-guard-state = import ./tests/claude-install-iac-guard.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-gist-guard-state = import ./tests/claude-gist-guard.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-docs-guard-state = import ./tests/claude-docs-guard.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-pr-assignee-nudge-state = import ./tests/claude-pr-assignee-nudge.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-lang-nudge-state = import ./tests/claude-lang-nudge.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          claude-ntn-auth-nudge-state = import ./tests/claude-ntn-auth-nudge.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          cc-pages-state = import ./tests/cc-pages.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          mise-release-age-state = import ./tests/mise-release-age.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          cursor-agent-state = import ./tests/cursor-agent.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          ntn-state = import ./tests/ntn.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          glab-state = import ./tests/glab.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          herdr-core-state = import ./tests/herdr-core.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          herdr-app-state = import ./tests/herdr-app.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          t3-code-state = import ./tests/t3-code.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          agy-state = import ./tests/agy.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          codex-state = import ./tests/codex.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          login-path-state = import ./tests/login-path.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          agent-render-host-state = import ./tests/agent-render-host.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          one-password-state = import ./tests/one-password.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          op-reason-state = import ./tests/op-reason.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          ask-reason-state = import ./tests/ask-reason.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          op-env-state = import ./tests/op-env.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          host-summary-state = import ./tests/host-summary.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              hostSummary
              privateHosts
              windowsHosts
              windowsGroups
              ;
          };
          groups-state = import ./tests/groups.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              windowsGroups
              ;
          };
          private-hosts-state = import ./tests/private-hosts.nix { inherit lib pkgs privateHosts; };
          local-flake-tmp-state = import ./tests/local-flake-tmp.nix { inherit lib pkgs mkHome; };
          local-flake-initial-state = import ./tests/local-flake-initial.nix { inherit lib pkgs mkHome; };
          hosts-with-state = import ./tests/hosts-with.nix {
            inherit
              lib
              pkgs
              system
              hostsWith
              ;
            inherit (self) homeConfigurations;
          };
          host-draft-state = import ./tests/host-draft.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          os-ca-bundle-state = import ./tests/os-ca-bundle.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          python-state = import ./tests/python.nix {
            inherit
              lib
              pkgs
              mkHome
              system
              ;
          };
          release-age-state = import ./tests/release-age.nix {
            inherit
              lib
              pkgs
              system
              inputs
              mkHome
              releaseAge
              ;
          };
        }
      );

      # 初回ブートストラップ用。
      #
      # programs.home-manager.enable が CLI を profile へ入れるのは
      # **初回の activate が成功した後**なので、1 回目は home-manager コマンドが
      # まだ存在しない。そこで flake から直接実行できるようにしておく:
      #
      #   nix run ~/dotfiles#home-manager -- switch --flake ~/dotfiles#<ホスト>
      #
      # `nix run home-manager` (レジストリ経由) ではなくこちらを使うこと。
      # レジストリ版は nixpkgs 同梱の別バージョンで、flake.lock で固定した
      # home-manager モジュールとバージョンがずれる可能性がある。
      # NOTE: rec の中では属性名 home-manager が input を影にするため、
      #       input 側は inputs. 経由で参照する。
      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        rec {
          home-manager = inputs.home-manager.packages.${system}.default;
          default = home-manager;

          # 閉包を SBOM 化して脆弱性データベース (OSV / GHSA / NVD) と照合する
          # 道具 (ADR 006)。flake-lock-age と同じく他のリポジトリからも呼べる:
          #
          #   nix run 'github:pollenjp/dotfiles?dir=nix#closure-scan' -- report
          #
          # sbomnix は焼き込まない。スキャナの版は「対象 flake の pin された
          # nixpkgs」から取る決めなので、script 側の nix build --inputs-from に
          # 任せる (焼き込むと dotfiles の pin が他リポジトリにも効いてしまう)。
          # 渡すのは、対象の pin で sbomnix を組めないときの退き先 (dotfiles の pin)
          # にする flake.lock だけ。チェックアウトから叩けば script の隣の flake.lock を
          # 読むので、store の app のときだけ要る。store へ写すのは flake.lock の
          # ファイル 1 つで、repo の source は参照しない (ADR 040)。
          closure-scan = pkgs.writeShellApplication {
            name = "closure-scan";
            runtimeInputs = [
              pkgs.coreutils
              pkgs.gnugrep
              pkgs.gawk
            ];
            runtimeEnv.CLOSURE_SCAN_DOTFILES_FLAKE_LOCK = "${./flake.lock}";
            text = builtins.readFile ./scripts/closure-scan.sh;
          };

          # flake.lock の pin を「公開から N 日以上経った revision」に限る道具。
          # 他のリポジトリからも呼べるように出している (dotfiles 専用ではない):
          #
          #   nix run 'github:pollenjp/dotfiles?dir=nix#flake-lock-age' -- check
          #
          # nix 自身は runtimeInputs に入れない。呼び出し側の nix
          # (Determinate 版など) をそのまま使わせる。
          flake-lock-age = pkgs.writeShellApplication {
            name = "flake-lock-age";
            # closure-scan を PATH へ入れるのは、store の app として update を
            # 叩いたときも完了時のスキャンを差し込めるようにするため
            # (チェックアウトから叩いたときは隣の closure-scan.sh を使う)。
            runtimeInputs = [
              pkgs.coreutils
              pkgs.curl
              pkgs.gnused
              pkgs.gnugrep
              closure-scan
            ];
            text = builtins.readFile ./scripts/flake-lock-age.sh;
          };

          # PR 全体の差分から変更ファイルを fzf で選び、選んだファイルだけの git diff を出す。
          # home には modules/packages.nix が入れる。switch せずに試すなら、見たい PR の branch の
          # checkout の中で:
          #
          #   nix run ~/ghq/github.com/pollenjp/dotfiles/nix#pjp-pr-diff
          pjp-pr-diff = pkgs.callPackage ./pkgs/pjp-pr-diff { };

          # .env の op:// の参照を 1 回の op で解き、値を環境変数に入れて program を起こす。home には home/modules/op-env.nix が
          # 1Password を使うマシンに入れる。switch せずに試すなら (参照があると op の承認の画面が出る):
          #
          #   nix run ./nix#pjp-op-env -- --dry-run
          #   nix run ./nix#pjp-op-env -- --reason "<なぜ値を読むか>" -- <program>
          pjp-op-env = pkgs.callPackage ./pkgs/pjp-op-env { };

          # 1Password の名前の参照を ID の参照に直す (値は出さない)。home には home/modules/op-env.nix が 1Password を使うマシンに
          # 入れる。switch せずに試すなら (項目ごとに op の承認の画面が出る):
          #
          #   nix run ./nix#pjp-op-ref -- --reason "<なぜ読むか>" "op://<vault>/<項目>/[<セクション>/]<欄>"
          pjp-op-ref = pkgs.callPackage ./pkgs/pjp-op-ref { };

          # GitHub との通信だけを gh の資格情報 (HTTPS) に向けて git を呼ぶ (git gh <コマンド>)。
          # home には modules/packages.nix が入れる。checks の git-gh-test もこれを流す。
          git-gh = pkgs.callPackage ./pkgs/git-gh { };

          # ghq の repo を選び、既定 branch を fetch と fast-forward で最新にする TUI (Rust)。
          # home には modules/packages.nix が入れる。switch せずに試すなら、一時の ghq root を指して:
          #
          #   nix run ./nix#pjp-ghq-pull -- --root <一時の ghq root>
          pjp-ghq-pull = pkgs.callPackage ./pkgs/pjp-ghq-pull { };

          # claude・agy・codex のコマンドと option を矢印キーで選んで起こす単一バイナリ agent-selector (略語 c・cs・a・x。Rust)。
          # home には modules/agent-selector.nix が claude・agy・codex のいずれかが有効なホストに入れる。switch せずに試すなら (端末で):
          #
          #   nix run ./nix#agent-selector -- claude -c
          agent-selector = pkgs.callPackage ./pkgs/agent-selector { };

          # ハブと子の道具 (pjp hub・child・mark・pack・mq)・skill と共通指示の render (pjp render) と入口 pjp (pkgs/pjp-tools)。home には
          # modules/pjp-tools.nix が、hc が入るホスト・agent-skills-private の道具を使うホスト・エージェントを使うホストに入れる。switch せずに
          # 試すなら (端末で):
          #
          #   nix run ./nix#pjp-tools -- --version
          pjp-tools = pkgs.callPackage ./pkgs/pjp-tools { };

          # skill と共通指示の render の pjp-render だけ (pkgs/pjp-tools の crate pjp-render。std だけで、すぐ作れる)。switch せずに試すなら:
          #
          #   nix run ./nix#pjp-render -- --help
          pjp-render = pkgs.callPackage ./pkgs/pjp-tools { crate = "pjp-render"; };

          # Notion の CLI (ntn)。nixpkgs に無いので、公式の配布物を版と sha256 で固定する (pkgs/ntn)。
          # home には modules/packages.nix が入れる。switch せずに試すなら:
          #
          #   nix run ./nix#ntn -- --version
          ntn = pkgs.callPackage ./pkgs/ntn { };

          # Codex CLI。nixpkgs の codex は使わず、公式の GitHub の release の codex-package を、Windows と同じ版と sha256 で固定する
          # (pkgs/codex。版と sha256 は Windows と共通の releases.json)。home には modules/packages.nix が入れる。switch せずに試すなら:
          #
          #   nix run ./nix#codex -- --version
          codex = pkgs.callPackage ./pkgs/codex { };

          # Claude Code。mise の claude@latest でも nixpkgs の claude-code でもなく、公式の GitHub の release の tar.gz を、Windows と同じ版と
          # sha256 で固定する (pkgs/claude-code。版と sha256 は Windows と共通の releases.json)。home には modules/packages.nix が入れる。
          # switch せずに試すなら:
          #
          #   nix run ./nix#claude-code -- --version
          claude-code = pkgs.callPackage ./pkgs/claude-code { };
        }
        # WSL の .exe の起動を記録する道具 (ADR 012)。bcc も WSL も Linux にしか無い。
        # home には home/modules/exe-exec-trace.nix が入れる。単体で試すなら:
        #
        #   sudo "$(nix build --no-link --print-out-paths ./nix#pjp-exe-exec-trace)/bin/pjp-exe-exec-trace"
        #   nix run ./nix#pjp-who-is-asking
        #
        # Google 日本語入力の設定とテキストを行き来させる道具 (ADR 015)。home には入れない (Windows の runner の google-ime が
        # 同じバイト列を Rust で組み立て、runner の試験がこれと突き合わせる)。単体で試すなら nix run ./nix#pjp-google-ime -- <引数>。
        #
        # WSL の eth0 の MTU を上限まで下げ続ける見張りは iproute2 を使う (Linux だけ)。PATH には置かず、
        # home/modules/wsl-mtu-guard.nix が system の unit の ExecStart にする。単体で試すなら (root が要る):
        #
        #   sudo "$(nix build --no-link --print-out-paths ./nix#pjp-wsl-mtu-guard)/bin/pjp-wsl-mtu-guard" eth0 1350
        #
        # WSL の xdg-open も WSL のマシンでしか使わない。home には home/modules/wsl-xdg-open.nix が入れる。
        # 単体で試すなら:
        #
        #   nix run ./nix#pjp-wsl-xdg-open -- <URL かファイルのパス>
        #
        # WSL の op (1Password CLI の wrapper。自作の OSS の op-reason の Release を版と SHA-256 で固定したもの) と op-reason-log も
        # WSL のマシンでしか使わない。home には home/modules/op-reason.nix が、Windows の op-reason.exe の場所の既定を足して
        # 包んで入れる (表示の言語は決めない)。単体で試すなら (承認の画面は出ない):
        #
        #   nix run ./nix#op-reason -- --version
        #   nix run ./nix#op-reason -- --skill
        #
        # ask-reason (自作の OSS。エージェントが人に何かを求めるコマンドを打つ直前に理由の窓を出す。Release を版と SHA-256 で固定した
        # もの) も Linux の配布物だけ。home には home/modules/ask-reason.nix が、Windows の ask-reason.exe の場所の既定を足して包んで入れる。
        # 単体で試すなら (窓は出ない):
        #
        #   nix run ./nix#ask-reason -- --version
        #   nix run ./nix#ask-reason -- rules
        #
        # herdr-core (hc) は公式の Linux 版だけを入れる (pkgs/herdr-core。版と sha256 は Windows と共通の releases.json)。
        # home には home/modules/herdr-core.nix が入れる。switch せずに試すなら:
        #
        #   nix run ./nix#herdr-core -- --version
        #
        # herdr-app (desktop app) も公式の Linux 版を入れる (pkgs/herdr-app。版と sha256 は同じ releases.json の app)。home には
        # home/modules/herdr-app.nix が入れる。switch せずに窓を開くなら (NixOS):
        #
        #   nix run ./nix#herdr-app
        // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          herdr-core = pkgs.callPackage ./pkgs/herdr-core { };
          herdr-app = pkgs.callPackage ./pkgs/herdr-app { };
          pjp-exe-exec-trace = pkgs.callPackage ./pkgs/pjp-exe-exec-trace { };
          pjp-who-is-asking = pkgs.callPackage ./pkgs/pjp-who-is-asking { };
          pjp-google-ime = pkgs.callPackage ./pkgs/pjp-google-ime { };
          pjp-wsl-mtu-guard = pkgs.callPackage ./pkgs/pjp-wsl-mtu-guard { };
          pjp-wsl-xdg-open = pkgs.callPackage ./pkgs/pjp-wsl-xdg-open { };
          op-reason = pkgs.callPackage ./pkgs/op-reason { };
          ask-reason = pkgs.callPackage ./pkgs/ask-reason { };
        }
      );

      # `nix run <flake>#<名前>` の入口。
      apps = forAllSystems (system: {
        flake-lock-age = {
          type = "app";
          program = "${self.packages.${system}.flake-lock-age}/bin/flake-lock-age";
          meta.description = "flake.lock の pin に最小経過日数を課す";
        };
        closure-scan = {
          type = "app";
          program = "${self.packages.${system}.closure-scan}/bin/closure-scan";
          meta.description = "閉包を SBOM 化して OSV / GHSA / NVD と照合する";
        };
      });

      formatter = forAllSystems (system: nixpkgs.legacyPackages.${system}.nixfmt);

      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShellNoCC {
            packages = [
              pkgs.shfmt
              pkgs.shellcheck
              pkgs.nixfmt
              # check-test-grep-q.sh が shfmt の構文木を jq で読む
              pkgs.jq
              # check-claude-frontmatter.sh が skill などの frontmatter を YAML として読む
              pkgs.yq-go
              # check-claude-frontmatter.sh が nix/scripts/agent-render.sh から pjp render で条件ブロックを展開する
              (pkgs.callPackage ./pkgs/pjp-tools { crate = "pjp-render"; })
              home-manager.packages.${system}.default
            ];
          };

          # pjp-ghq-pull (pkgs/pjp-ghq-pull。Rust) を直すときの道具。rustc は C の linker で link するので
          # mkShellNoCC ではなく mkShell。default には足さない (CI の lint が入る default の devShell を重くしない)。
          # nix/pkgs/pjp-ghq-pull の中で:
          #
          #   nix develop ../..#pjp-ghq-pull --command cargo test
          pjp-ghq-pull = pkgs.mkShell {
            packages = [
              pkgs.cargo
              pkgs.rustc
              pkgs.clippy
              pkgs.rustfmt
              # テストが bare の remote と clone を作る git と、repo の一覧を読む ghq
              pkgs.git
              pkgs.ghq
            ];
          };

          # ハブと子の道具 (pkgs/pjp-tools。Rust の workspace) を直すときの道具 (pjp-ghq-pull と同じく mkShell)。試験はハブを一時
          # ディレクトリに作るので git も入れる。nix/pkgs/pjp-tools の中で:
          #
          #   nix develop ../..#pjp-tools --command cargo test --workspace
          pjp-tools = pkgs.mkShell {
            packages = [
              pkgs.cargo
              pkgs.rustc
              pkgs.clippy
              pkgs.rustfmt
              pkgs.git
            ];
          };

          # agent-selector (pkgs/agent-selector。Rust) を直すときの道具 (pjp-ghq-pull と同じく mkShell)。
          # nix/pkgs/agent-selector の中で:
          #
          #   nix develop ../..#agent-selector --command cargo test
          agent-selector = pkgs.mkShell {
            packages = [
              pkgs.cargo
              pkgs.rustc
              pkgs.clippy
              pkgs.rustfmt
            ];
          };
        }
      );
    };
}
