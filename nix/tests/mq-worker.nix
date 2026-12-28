# home/options.nix の dotfiles.mq.worker (pjp mq の release 専用ワーカーの、このホストだけの CLI とアカウントと強さ) から作られる
# ~/.local/state/dotfiles/mq.host.toml の中身と、書けない値で評価が止まることを、評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
#
# ## 確かめること
#
#   - 宣言の無いホスト (既定) には mq.host.toml を置かない
#   - 宣言すると、値の行だけを宣言の値にした、見本 (pjp-mq の assets/host-mq.toml。読み手の pjp mq の試験が読めることを確かめる) を置く。
#     見本と同じ値なら、見本と 1 字も違わない
#   - 強さは、書かない・level・model と effort の両方のどれか。ほかの組と、cli が無いものは、評価で止まる
#   - account は、cli の次の行に書く。書ける値は、読み手の pjp mq と同じ (値の見本 accounts.json を、読み手の試験と共有する)
#   - 知らないキー・知らない CLI とレベルと effort・使えない字の model は、評価で止まる
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  file = ".local/state/dotfiles/mq.host.toml";
  filesWith =
    worker:
    (mkHome {
      username = "tester";
      inherit system;
      # pjp-tools は minimum に入らない (使う道具が要る) ので、作り物のホストで足す
      claude.enable = true;
      modules = [ { dotfiles.mq = { inherit worker; }; } ];
    }).config.home.file;
  textOf = worker: (filesWith worker).${file}.text;
  rejects = worker: !(builtins.tryEval (builtins.deepSeq (textOf worker) true)).success;

  sample = builtins.readFile ../pkgs/pjp-tools/crates/pjp-mq/assets/host-mq.toml;
  same = {
    cli = "claude";
    model = "claude-opus-5-6";
    effort = "high";
  };
  other = {
    cli = "agy";
    model = "gemini-4-neon-high";
    effort = "low";
  };

  cases = [
    {
      name = "宣言の無いホストには mq.host.toml を置かない";
      ok = !(filesWith null ? ${file});
    }
    {
      name = "見本と同じ値なら、見本と 1 字も違わない";
      ok = textOf same == sample;
    }
    {
      name = "どの形でも、値の行だけを宣言の値にし、ほかの行 (コメント・schema・表の名前) は見本のまま";
      ok =
        let
          rest =
            text:
            builtins.filter (l: builtins.match "(cli|account|level|model|effort) = .*" l == null) (
              lib.splitString "\n" text
            );
        in
        builtins.all
          (
            worker:
            builtins.fromTOML (textOf worker) == {
              schema = 1;
              release = { inherit worker; };
            }
            && rest (textOf worker) == rest sample
          )
          [
            { cli = "agy"; }
            {
              cli = "codex";
              level = "L3";
            }
            other
            (same // { account = "work"; })
            {
              cli = "agy";
              account = "default";
            }
          ];
    }
    {
      name = "account は、cli の次の行に書く";
      ok =
        lib.hasSuffix
          ''
            [release.worker]
            cli = "claude"
            account = "work"
            level = "L3"
          ''
          (textOf {
            level = "L3";
            account = "work";
            cli = "claude";
          });
    }
    {
      name = "account に書ける値は、読み手の pjp mq と同じ";
      ok =
        let
          samples = builtins.fromJSON (
            builtins.readFile ../pkgs/pjp-tools/crates/pjp-hc-child/tests/accounts.json
          );
          with' = account: {
            cli = "claude";
            inherit account;
          };
        in
        builtins.all (a: lib.hasInfix "\naccount = \"${a}\"\n" (textOf (with' a))) samples.ok
        && builtins.all (a: rejects (with' a)) (samples.bad ++ [ 1 ]);
    }
    {
      name = "書けない組 (cli が無い・level と model か effort・model と effort の片方だけ) は評価で止まる";
      ok = builtins.all rejects [
        { level = "L2"; }
        { account = "work"; }
        (builtins.removeAttrs same [ "cli" ])
        (builtins.removeAttrs same [ "model" ])
        (builtins.removeAttrs same [ "effort" ])
        (same // { level = "L2"; })
        {
          cli = "claude";
          level = "L2";
          model = "claude-opus-5-6";
        }
        {
          cli = "claude";
          level = "L2";
          effort = "high";
        }
      ];
    }
    {
      name = "知らないキー・知らない CLI・知らないレベル・知らない effort は評価で止まる";
      ok =
        builtins.all (v: rejects (same // v)) [
          { machine = "box-a"; }
          { cli = "gemini"; }
          { effort = "ultra"; }
        ]
        &&
          builtins.all
            (
              level:
              rejects {
                cli = "claude";
                inherit level;
              }
            )
            [
              "L5"
              "l2"
              "2"
              2
            ];
    }
    {
      name = "model は空・- で始まる・空白・改行・引用符・バックスラッシュを含む字なら評価で止まり、[1m] のような字は通る";
      ok =
        builtins.all (model: rejects (same // { inherit model; })) [
          ""
          "-x"
          "a b"
          "a\nb"
          "a\"b"
          "a\\b"
        ]
        && lib.hasInfix ''model = "claude-opus-5-6[1m]"'' (
          textOf (same // { model = "claude-opus-5-6[1m]"; })
        );
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "mq-worker-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "mq-worker-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
