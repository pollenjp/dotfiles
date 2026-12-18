# home/options.nix の dotfiles.github.tokens (このホストで使う GitHub の token (PAT) の置き場の宣言) から作られる
# ~/.local/state/dotfiles/github-tokens.json の中身と、書けない値で評価が止まりエラー文に書いた字が出ないことを、評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (github-tokens-state) から呼ぶ。
#
# ## 確かめること
#
#   - 宣言が無くても github-tokens.json を置き、中身は {"hosts":{}} と改行だけ (minimum のエージェントなしホストでも置く)
#   - mkHome の github 引数 (github.tokens) でも、modules (dotfiles.github.tokens) でも同じ宣言を書ける
#   - ホストごとに account・item・label が入る (キー順は account, item, label)。label 省略時は account を小文字化した値、
#     item 省略時は null で、書けばそのまま入る
#   - ホスト名・account・label・item の規則外・知らないキー・表でない値・token 接頭辞 (ghp_・gho_・ghu_・ghs_・ghr_・github_pat_) は
#     評価で止まり、止めるときの文に書いた字を出さない (option の型は anything で assertions のみで検証する)
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  homeWith =
    github: modules:
    mkHome {
      username = "tester";
      inherit system modules github;
    };
  configWith = github: (homeWith github [ ]).config;

  file = ".local/state/dotfiles/github-tokens.json";
  text = cfg: cfg.home.file.${file}.text;
  stateOf = cfg: builtins.fromJSON (text cfg);

  rejects =
    tokens:
    !(builtins.tryEval (
      builtins.deepSeq (text (configWith {
        inherit tokens;
      })) true
    )).success;

  githubTokens = import ../lib/github-tokens.nix { inherit lib; };
  failedMessages =
    tokens: map (a: a.message) (builtins.filter (a: !a.assertion) (githubTokens.assertions tokens));
  quiet = secret: msgs: msgs != [ ] && !(builtins.any (lib.hasInfix secret) msgs);

  fakeGhp = "ghp_000000000000000000000000000000000000";
  fakePat = "github_pat_000000000000000000000000000000000000";
  item = "op://abcdefghijklmnopqrstuvwxyz/zyxwvutsrqponmlkjihgfedcba/credential";

  byDefault = configWith { };
  basic = configWith {
    tokens."github.com" = {
      account = "bot-user";
      inherit item;
    };
  };
  upperAccount = configWith {
    tokens."github.com" = {
      account = "BotUser-1";
    };
  };
  customLabel = configWith {
    tokens."ghe.example.co.jp" = {
      account = "BotUser";
      label = "ghe.bot_1-main";
      item = "op://vault/item/sec/field";
    };
  };
  viaModules =
    (homeWith { } [
      {
        dotfiles.github.tokens."github.com" = {
          account = "bot-user";
          inherit item;
        };
      }
    ]).config;

  cases = [
    {
      name = "宣言が無くても github-tokens.json を置き、中身は {\"hosts\":{}} と改行だけ (minimum でも置く)";
      ok = text byDefault == "{\"hosts\":{}}\n";
    }
    {
      name = "mkHome の github.tokens で account・item・label (省略時は account) が exact JSON 形式で入る";
      ok =
        text basic
        == "{\"hosts\":{\"github.com\":{\"account\":\"bot-user\",\"item\":\"${item}\",\"label\":\"bot-user\"}}}\n";
    }
    {
      name = "account に大文字が含まれ label 省略時は account を小文字化した値が label になり、item 省略時は null";
      ok =
        stateOf upperAccount == {
          hosts."github.com" = {
            account = "BotUser-1";
            item = null;
            label = "botuser-1";
          };
        };
    }
    {
      name = "label とセクション付き item を明示すると書いた字のまま入り、改行で終わる";
      ok =
        stateOf customLabel == {
          hosts."ghe.example.co.jp" = {
            account = "BotUser";
            item = "op://vault/item/sec/field";
            label = "ghe.bot_1-main";
          };
        }
        && lib.hasSuffix "\n" (text customLabel);
    }
    {
      name = "modules の dotfiles.github.tokens でも mkHome の引数と同じになる";
      ok = text viaModules == text basic;
    }
    {
      name = "ホスト名が規則外 (大文字・先頭/末尾の . や -・65 字・空白・_・token 接頭辞) だと評価で止まる";
      ok = builtins.all (h: rejects { ${h}.account = "bot-user"; }) [
        "GitHub.com"
        ".github.com"
        "github.com."
        "-github.com"
        "github.com-"
        "a2345678901234567890123456789012345678901234567890123456789012345"
        "github com"
        "github_com"
        fakeGhp
        fakePat
      ];
    }
    {
      name = "ホスト名に token を書いて止めるときの文は数だけを出し、書いた字を出さない";
      ok =
        let
          msgs = failedMessages { ${fakeGhp}.account = "bot-user"; };
        in
        quiet fakeGhp msgs && builtins.any (lib.hasInfix "1 個") msgs;
    }
    {
      name = "account が無い・規則外 (@me・先頭/末尾ハイフン・40 字・_・token 接頭辞・非文字列) だと評価で止まり、値を出さない";
      ok =
        rejects { "github.com" = { }; }
        && builtins.all (a: rejects { "github.com".account = a; }) [
          ""
          "@me"
          "-bot"
          "bot-"
          "bot_user"
          "a234567890123456789012345678901234567890"
          fakeGhp
          fakePat
          123
        ]
        && quiet fakeGhp (failedMessages {
          "github.com".account = fakeGhp;
        })
        && quiet fakePat (failedMessages {
          "github.com".account = fakePat;
        });
    }
    {
      name = "label が規則外 (大文字・空白・空・先頭ドット・65 字・全 6 種の token 接頭辞・非文字列) だと評価で止まり、値を出さない";
      ok =
        builtins.all
          (
            l:
            rejects {
              "github.com" = {
                account = "bot-user";
                label = l;
              };
            }
          )
          [
            "Main"
            "a b"
            ""
            ".x"
            "a2345678901234567890123456789012345678901234567890123456789012345"
            "ghp_abc"
            "gho_abc"
            "ghu_abc"
            "ghs_abc"
            "ghr_abc"
            "github_pat_abc"
            123
            null
          ]
        && quiet fakeGhp (failedMessages {
          "github.com" = {
            account = "bot-user";
            label = fakeGhp;
          };
        })
        && quiet fakePat (failedMessages {
          "github.com" = {
            account = "bot-user";
            label = fakePat;
          };
        });
    }
    {
      name = "item が規則外 (生の token・空・欄なし・改行あり・非文字列) だと評価で止まり、値を出さない";
      ok =
        builtins.all
          (
            v:
            rejects {
              "github.com" = {
                account = "bot-user";
                item = v;
              };
            }
          )
          [
            fakeGhp
            ""
            "op://a/b"
            "op://a/b/c/d/e"
            "${item}\n"
            123
          ]
        && quiet fakeGhp (failedMessages {
          "github.com" = {
            account = "bot-user";
            item = fakeGhp;
          };
        });
    }
    {
      name = "形を誤った宣言 (tokens・ホストの値に文字列・知らないキー token) は評価で止まり、文に書いた字を出さない";
      ok =
        rejects fakeGhp
        && rejects { "github.com" = fakeGhp; }
        && rejects {
          "github.com" = {
            account = "bot-user";
            token = fakeGhp;
          };
        }
        && quiet fakeGhp (failedMessages fakeGhp)
        && quiet fakeGhp (failedMessages {
          "github.com" = fakeGhp;
        })
        && quiet fakeGhp (failedMessages {
          "github.com" = {
            account = "bot-user";
            token = fakeGhp;
          };
        });
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "github-tokens-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "github-tokens-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
