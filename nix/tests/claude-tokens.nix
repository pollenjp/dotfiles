# home/options.nix の dotfiles.claude.tokens (このホストのどのアカウントに、どの claude setup-token の token を置いたかの宣言) から作られる
# ~/.local/state/dotfiles/claude-tokens.json の中身と、素の claude (default) を宣言したときの wrapper と PATH、書けない値で評価が止まることを、
# 評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (claude-tokens-state) から呼ぶ。
#
# ## 確かめること
#
#   - 宣言が無くても claude-tokens.json を置き、中身は {"accounts":{}} と改行だけ。wrapper を置かず、login の PATH も変えない
#   - mkHome の claude 引数 (claude.tokens) でも、modules (dotfiles.claude.tokens) でも同じ宣言を書ける
#   - アカウントごとに label・item が入る。label は書かなければアカウントの名前、item は書かなければ null で、書けば参照の字のまま
#   - default (素の claude) を宣言すると、~/.local/share/claude-account/bin/claude を claude-account の script への link にし、login の
#     環境の PATH (home.sessionPath) の頭と、対話のシェル (fish・bash) の mise activate の後 (順番 2000) で PATH の頭に置き直す行を足す
#   - 名前は claude-account のアカウントの名前の形 (英小文字・数字で始まり、英小文字・数字・- と _ だけで 32 字まで。sk-ant- で始まらない。
#     account・selector は使えない)。label は英小文字・数字で始まり、英小文字・数字・. - _ だけで 64 字まで (sk-ant- で始まらない)。
#     item は欄まで書いた op:// の参照か null。どれも外れると評価で止まり、止めるときの文に書いた字 (token の値を書いてしまったときの値) を
#     出さない (名前は数だけ、label と item は宣言の名前だけを出す)
#   - 形を誤った宣言 (tokens に文字列・アカウントの値に文字列・知らないキー (token = …)・文字列でない label) も評価で止まり、止めるときの
#     文に書いた字を出さない (option の型は anything で、型の誤りの文は値を出すので、型では止めない)
#   - Claude Code を入れないホスト (claude.enable = false) には置かない (読む claude-account が無い)
#   - 既定のアカウント (personal・work) を宣言すると、claude-account の package (passthru.tokenDefaults) に token のアカウントにする既定の
#     アカウントとして、既定のアカウントの並びで渡す (dotfiles-private の ADR 136)。宣言の無い既定のアカウント・既定でない名前・素の claude
#     (default) は渡さない。既定のアカウントの宣言では素の claude の wrapper を置かない
#   - T3 Code を入れるホスト (Linux だけ) の t3 は宣言すると評価で止まり (T3 Code は claude-t3 の launcher を通らない)、package に宣言で token に
#     できない既定のアカウント (passthru.blockedDefaults) として渡す。T3 Code の無いホストの t3 (claude-account add で足したアカウント) は宣言でき、
#     token のアカウントにする既定のアカウントにも、宣言で token にできない既定のアカウントにも入れない
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  homeWith =
    claude: modules:
    mkHome {
      username = "tester";
      inherit system modules;
      # Claude Code 一式は minimum に入らない (使うホストが足す) ので、作り物のホストで足す
      claude = {
        enable = true;
      }
      // claude;
    };
  configWith = claude: (homeWith claude [ ]).config;

  file = ".local/state/dotfiles/claude-tokens.json";
  wrapper = ".local/share/claude-account/bin/claude";
  bareDir = "$HOME/.local/share/claude-account/bin";
  text = cfg: cfg.home.file.${file}.text;
  stateOf = cfg: builtins.fromJSON (text cfg);

  # その宣言を書くと評価で止まる (型の誤りの throw と、assertions の throw を tryEval で拾う)
  rejects =
    tokens:
    !(builtins.tryEval (
      builtins.deepSeq (text (configWith {
        inherit tokens;
      })) true
    )).success;

  # 止めるときの文は、home/modules/claude.nix が assertions に渡す lib/claude-tokens.nix の list から読む (home-manager は失敗した
  # assertion があると config と options を読むところで止めるので、組み立てたホストからは文を読めない。claude.nix がこの list を
  # 渡していることは、上の rejects で確かめる)
  claudeTokens = import ../lib/claude-tokens.nix { inherit lib; };
  failedMessages =
    tokens: map (a: a.message) (builtins.filter (a: !a.assertion) (claudeTokens.assertions tokens));
  # 止める文のどれにも fakeValue が無く、止める文がある
  quiet = msgs: msgs != [ ] && !(builtins.any (lib.hasInfix fakeValue) msgs);
  # 作り物の値 (token の形の字)。止めるときの文に出てはいけない
  fakeValue = "sk-ant-oat01-000000000000000000000000000000000000000000000000";

  isLinux = pkgs.stdenv.hostPlatform.isLinux;
  # home.packages の claude-account の package。tokenDefaultsOf は、受けた token のアカウントにする既定のアカウント (passthru.tokenDefaults。
  # 見つからなければ null)
  claudeAccountOf =
    cfg:
    lib.findFirst (p: (p.name or "") == "claude-account") {
      tokenDefaults = null;
      blockedDefaults = null;
    } cfg.home.packages;
  tokenDefaultsOf = cfg: (claudeAccountOf cfg).tokenDefaults;
  # 宣言で token にできない既定のアカウント (passthru.blockedDefaults。見つからなければ null)
  blockedDefaultsOf = cfg: (claudeAccountOf cfg).blockedDefaults;
  # T3 Code を入れるホスト (t3 が既定のアカウントになる。T3 Code は Linux だけ)
  t3HostWith =
    tokens:
    (homeWith { inherit tokens; } [
      {
        dotfiles.t3Code.enable = true;
      }
    ]).config;
  rejectsOnT3Host =
    tokens: !(builtins.tryEval (builtins.deepSeq (text (t3HostWith tokens)) true)).success;

  byDefault = configWith { };
  three = configWith {
    tokens."alt" = { };
  };
  viaModules =
    (homeWith { } [
      {
        dotfiles.claude.tokens."alt" = { };
      }
    ]).config;
  # 値は作り物 (vault と項目の ID の形の字と、欄の ID)
  item = "op://abcdefghijklmnopqrstuvwxyz/zyxwvutsrqponmlkjihgfedcba/credential";
  bare = configWith {
    tokens = {
      default = {
        label = "main";
        inherit item;
      };
      "alt" = { };
    };
  };
  personalOnly = configWith {
    tokens.personal = { };
  };
  bothDefaults = configWith {
    tokens = {
      work = { };
      personal.label = "personal.v2";
    };
  };
  noClaude =
    (mkHome {
      username = "tester";
      inherit system;
      claude = {
        enable = false;
        tokens.default = { };
      };
    }).config;

  cases = [
    {
      name = "宣言が無くても claude-tokens.json を置き、中身は {\"accounts\":{}} と改行だけ";
      ok = text byDefault == "{\"accounts\":{}}\n";
    }
    {
      name = "宣言が無ければ素の claude の wrapper を置かず、login の PATH の頭に足さない";
      ok = !(byDefault.home.file ? ${wrapper}) && !(builtins.elem bareDir byDefault.home.sessionPath);
    }
    {
      name = "mkHome の claude 引数で tokens.\"alt\" を書くと、label (アカウントの名前)・item (null) が入る";
      ok =
        stateOf three == {
          accounts = {
            "alt" = {
              label = "alt";
              item = null;
            };
          };
        };
    }
    {
      name = "modules の dotfiles.claude.tokens でも同じ宣言を書ける";
      ok = text viaModules == text three;
    }
    {
      name = "label・item は書いた字のまま入り、claude-tokens.json は改行で終わる";
      ok =
        stateOf bare == {
          accounts = {
            default = {
              label = "main";
              inherit item;
            };
            "alt" = {
              label = "alt";
              item = null;
            };
          };
        }
        && lib.hasSuffix "\n" (text bare);
    }
    {
      name = "alt だけの宣言 (default なし) では wrapper を置かない";
      ok = !(three.home.file ? ${wrapper});
    }
    {
      name = "default を宣言すると、~/.local/share/claude-account/bin/claude を claude-account の script への link にする";
      ok =
        bare.home.file ? ${wrapper}
        && lib.hasSuffix "/bin/claude-account" (toString bare.home.file.${wrapper}.source);
    }
    {
      name = "default を宣言すると、wrapper の dir を login の環境の PATH (home.sessionPath) の頭に足す";
      ok = builtins.head bare.home.sessionPath == bareDir;
    }
    {
      name = "default を宣言すると、対話の fish と bash で mise activate の後に wrapper の dir を PATH の頭に置き直す";
      ok =
        let
          fish = bare.programs.fish.interactiveShellInit;
          bash = bare.programs.bash.initExtra;
          fishLine = "set -gx PATH \"$HOME/.local/share/claude-account/bin\"";
          miseFish = "activate fish | source";
          miseBash = "activate bash)\"";
          after =
            s: a: b:
            lib.hasInfix a s && lib.hasInfix b s && lib.hasInfix b (lib.last (lib.splitString a s));
        in
        after fish miseFish fishLine
        && after bash miseBash "_claude_bare_bin=\"$HOME/.local/share/claude-account/bin\"";
    }
    {
      name = "名前が claude-account の名前の形でない (大文字・空白・- で始まる・33 字・sk-ant- で始まる・account・selector) と評価で止まる";
      ok = builtins.all (n: rejects { ${n} = { }; }) [
        "Personal"
        "my ws"
        "-x"
        "a23456789012345678901234567890123"
        fakeValue
        "account"
        "selector"
      ];
    }
    {
      name = "名前に token を書いて止めるときの文は、数だけを出し、書いた字を出さない";
      ok =
        let
          msgs = failedMessages { ${fakeValue} = { }; };
        in
        msgs != [ ]
        && builtins.any (lib.hasInfix "1 個") msgs
        && !(builtins.any (lib.hasInfix fakeValue) msgs);
    }
    {
      name = "label が呼び名の形でない (大文字・空白・空・65 字・sk-ant- で始まる) と評価で止まる";
      ok = builtins.all (l: rejects { "alt".label = l; }) [
        "Main"
        "a b"
        ""
        "a2345678901234567890123456789012345678901234567890123456789012345"
        fakeValue
      ];
    }
    {
      name = "label に値を書いて止めるときの文は、宣言の名前を出し、値を出さない";
      ok =
        let
          msgs = failedMessages { "alt".label = fakeValue; };
        in
        msgs != [ ]
        && builtins.any (lib.hasInfix "dotfiles.claude.tokens.alt.label") msgs
        && !(builtins.any (lib.hasInfix fakeValue) msgs);
    }
    {
      name = "item に値・空の字・欄の無い op://<vault>/<項目>・改行を含む字を書くと評価で止まり、文に値を出さない";
      ok =
        builtins.all (v: rejects { "alt".item = v; }) [
          fakeValue
          ""
          "op://abcdefghijklmnopqrstuvwxyz/zyxwvutsrqponmlkjihgfedcba"
          "${item}\n"
        ]
        && (
          let
            msgs = failedMessages { "alt".item = fakeValue; };
          in
          builtins.any (lib.hasInfix "dotfiles.claude.tokens.alt.item") msgs
          && !(builtins.any (lib.hasInfix fakeValue) msgs)
        );
    }
    {
      name = "ふつうの名前・label・item (書かない・op://<vault>/<項目>/<欄>) は通る";
      ok =
        !(rejects { "alt" = { }; })
        && !(rejects {
          default = {
            label = "main.v2_x-1";
            inherit item;
          };
        });
    }
    {
      name = "形を誤った宣言 (tokens・アカウントの値に文字列・知らないキー token・文字列でない label) は評価で止まり、文に書いた字を出さない";
      ok =
        rejects fakeValue
        && rejects { alt = fakeValue; }
        && rejects { alt.token = fakeValue; }
        && rejects { alt.label = 5; }
        && quiet (failedMessages fakeValue)
        && quiet (failedMessages {
          alt = fakeValue;
        })
        && quiet (failedMessages {
          alt.token = fakeValue;
        })
        && builtins.any (lib.hasInfix "dotfiles.claude.tokens.alt") (failedMessages {
          alt.token = fakeValue;
        });
    }
    {
      name = "Claude Code を入れないホスト (claude.enable = false) には claude-tokens.json も wrapper も置かない";
      ok = !(noClaude.home.file ? ${file}) && !(noClaude.home.file ? ${wrapper});
    }
    {
      name = "宣言が無ければ、claude-account の package に token のアカウントにする既定のアカウントを渡さない";
      ok = tokenDefaultsOf byDefault == [ ];
    }
    {
      name = "既定のアカウント personal を宣言すると、claude-account の package に token のアカウントとして渡し (work は渡さない)、claude-tokens.json にも入る。素の claude の wrapper は置かない";
      ok =
        tokenDefaultsOf personalOnly == [ "personal" ]
        &&
          stateOf personalOnly == {
            accounts.personal = {
              label = "personal";
              item = null;
            };
          }
        && !(personalOnly.home.file ? ${wrapper});
    }
    {
      name = "personal と work を宣言すると、既定のアカウントの並び (personal・work) で渡す";
      ok =
        tokenDefaultsOf bothDefaults == [
          "personal"
          "work"
        ];
    }
    {
      name = "既定でない名前 (alt) と素の claude (default) は、token のアカウントにする既定のアカウントに入れない";
      ok = tokenDefaultsOf bare == [ ] && tokenDefaultsOf three == [ ];
    }
    {
      name = "T3 Code の無いホストの t3 (claude-account add で足したアカウント) は宣言でき、token のアカウントにする既定のアカウントにも、宣言で token にできない既定のアカウントにも入れない";
      ok =
        let
          cfg = configWith {
            tokens.t3 = { };
          };
        in
        !(rejects { t3 = { }; }) && tokenDefaultsOf cfg == [ ] && blockedDefaultsOf cfg == [ ];
    }
  ]
  ++ lib.optionals isLinux [
    {
      name = "T3 Code を入れるホストで t3 を宣言すると評価で止まる (T3 Code は claude-t3 の launcher を通らず、token が届かない)";
      ok = rejectsOnT3Host { t3 = { }; };
    }
    {
      name = "T3 Code を入れるホストでも personal は宣言でき、t3 は token のアカウントにせず、宣言で token にできない既定のアカウントとして渡す";
      ok =
        let
          cfg = t3HostWith { personal = { }; };
        in
        !(rejectsOnT3Host { personal = { }; })
        && tokenDefaultsOf cfg == [ "personal" ]
        && blockedDefaultsOf cfg == [ "t3" ];
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "claude-tokens-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "claude-tokens-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
