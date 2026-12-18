# dotfiles.github.tokens (このホストで使う GitHub の token (PAT) の置き場の宣言。home/options.nix) から、
# ~/.local/state/dotfiles/github-tokens.json の中身と、宣言を確かめる home-manager の assertions を作る。
#
#   stateText <tokens>   github-tokens.json の中身 (改行で終わる)。宣言が無くても {"hosts":{}}。
#                        label は書かなければ account を小文字化した値、item は書かなければ null。
#                        形の違う宣言では、書いた字を出さない文で止まる (assertions が先に止める)
#   assertions <tokens>  表か・ホスト名の形・値が表か・知らないキー・account の形・label の形・item の形を確かめる assertions の list
#
# option の型は anything (home/options.nix) で、形はここの assertions だけで見る。型 (attrsOf submodule・str) の誤りの文は、
# 定義の値をそのまま出すため (宣言に token の値を書いてしまったときに、評価の誤りの文から端末や CI のログへ値が出る)。
# 止める文には、ホスト名は数だけ、account・label・item・知らないキーは宣言のホスト名だけを出す。
#
# Windows の runner (win/runner/src/host.rs の parse_github_tokens・github_tokens_json) も同じ規則で検証し、同じバイト列の JSON を書く
# (Linux の CI が win/runner/tests/claude_parity.rs で stateText と assertions を突き合わせる)。
{ lib }:

let
  # 宣言の値 (表) に書けるキー
  keys = [
    "account"
    "label"
    "item"
  ];

  # GitHub の token の接頭辞。誤って生の token を書いた宣言を弾く
  tokenPrefixes = [
    "ghp_"
    "gho_"
    "ghu_"
    "ghs_"
    "ghr_"
    "github_pat_"
  ];

  hasTokenPrefix = s: builtins.any (p: lib.hasPrefix p s) tokenPrefixes;

  # キー (GitHub のホスト名): 英小文字・数字・. - のみ、先頭と末尾は英小文字または数字、1〜64 字、token の接頭辞は拒否
  hostOk =
    h:
    builtins.isString h
    && builtins.stringLength h <= 64
    && builtins.match "[a-z0-9]([a-z0-9.-]*[a-z0-9])?" h != null
    && !(hasTokenPrefix h);

  # account (必須): GitHub ユーザー名形式 (英数字で始まり英数字で終わる、英数字と - のみ 1〜39 字)、token の接頭辞は拒否
  accountOk =
    a:
    builtins.isString a
    && builtins.stringLength a <= 39
    && builtins.match "[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?" a != null
    && !(hasTokenPrefix a);

  # label (任意): 英小文字・数字で始まり、英小文字・数字・. - _ のみ 1〜64 字、token の接頭辞は拒否
  labelOk =
    l:
    builtins.isString l
    && builtins.stringLength l <= 64
    && builtins.match "[a-z0-9][a-z0-9._-]*" l != null
    && !(hasTokenPrefix l);

  # item (任意、既定 null): 欄まで書いた 1Password の参照 (op://<vault>/<項目>/<欄>、セクションがあれば op://<vault>/<項目>/<セクション>/<欄>)
  itemOk =
    i:
    i == null
    || (
      builtins.isString i
      && builtins.match "op://[^/[:cntrl:]]+/[^/[:cntrl:]]+/[^/[:cntrl:]]+(/[^/[:cntrl:]]+)?" i != null
    );

  # label 省略時は account を小文字化した値を使う (accountOk を満たせば必ず labelOk を満たす)
  effectiveLabel = t: if t ? label then t.label else lib.toLower t.account;

  entryOk =
    t:
    builtins.isAttrs t
    && builtins.all (k: builtins.elem k keys) (builtins.attrNames t)
    && t ? account
    && accountOk t.account
    && labelOk (effectiveLabel t)
    && itemOk (t.item or null);

  shapeOk =
    tokens:
    builtins.isAttrs tokens
    && builtins.all (h: hostOk h && entryOk tokens.${h}) (builtins.attrNames tokens);
in
{
  #   {"hosts":{"github.com":{"account":"bot-user","item":"op://vault/item/credential","label":"bot-user"}}}
  stateText =
    tokens:
    if shapeOk tokens then
      builtins.toJSON {
        hosts = lib.mapAttrs (_: t: {
          inherit (t) account;
          item = t.item or null;
          label = effectiveLabel t;
        }) tokens;
      }
      + "\n"
    else
      throw "github.nix: dotfiles.github.tokens の形が違います (書いた字は出しません。assertions の文を見てください)";

  assertions =
    tokens:
    let
      isSet = builtins.isAttrs tokens;
      hosts = if isSet then builtins.attrNames tokens else [ ];
      badHosts = builtins.filter (h: !(hostOk h)) hosts;
      goodHosts = builtins.filter hostOk hosts;
      notSets = builtins.filter (h: !(builtins.isAttrs tokens.${h})) goodHosts;
      sets = builtins.filter (h: builtins.isAttrs tokens.${h}) goodHosts;
      unknownKeys = builtins.filter (
        h: builtins.any (k: !(builtins.elem k keys)) (builtins.attrNames tokens.${h})
      ) sets;
      badAccounts = builtins.filter (
        h: !(tokens.${h} ? account) || !(accountOk tokens.${h}.account)
      ) sets;
      badLabels = builtins.filter (h: tokens.${h} ? label && !(labelOk tokens.${h}.label)) sets;
      badItems = builtins.filter (h: !(itemOk (tokens.${h}.item or null))) sets;
      opt = h: "dotfiles.github.tokens.${builtins.toJSON h}";
    in
    [
      {
        assertion = isSet;
        message = ''
          github.nix: dotfiles.github.tokens は、GitHub ホスト名ごとの表 ({ "github.com" = { account = …; label = …; item = …; }; }) で書いてください (書いた字は出しません)。
          token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)。
        '';
      }
      # ホスト名に token の値を書いてしまったときに、端末や CI のログへ出ないよう、規則に合わないホスト名は数だけを出す
      {
        assertion = badHosts == [ ];
        message = ''
          github.nix: dotfiles.github.tokens のキー (GitHub ホスト名) のうち ${toString (builtins.length badHosts)} 個が、ホスト名の形ではありません (書いた字は出しません)。
          英小文字・数字で始まり英小文字・数字で終わる、英小文字・数字・. - だけで 64 字までにしてください (token の接頭辞は使えない)。
          token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)。
        '';
      }
      {
        assertion = notSets == [ ];
        message = ''
          github.nix: ${
            lib.concatMapStringsSep "・" opt notSets
          } は、表 ({ account = …; label = …; item = …; }) で書いてください (書いた字は出しません)。
          token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)。
        '';
      }
      {
        assertion = unknownKeys == [ ];
        message = ''
          github.nix: ${
            lib.concatMapStringsSep "・" opt unknownKeys
          } に、知らないキーがあります (書けるのは account・label・item。書いた字は出しません)。
          token の値は宣言に書きません (1Password から pjp token-push で配る)。値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)。
        '';
      }
      {
        assertion = badAccounts == [ ];
        message = ''
          github.nix: ${
            lib.concatMapStringsSep "・" (h: "${opt h}.account") badAccounts
          } が無いか、GitHub ユーザー名の形ではありません (書いた字は出しません)。
          英数字で始まり英数字で終わる、英数字と - だけで 1〜39 字にしてください (token の接頭辞は使えない)。
          token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)。
        '';
      }
      {
        assertion = badLabels == [ ];
        message = ''
          github.nix: ${
            lib.concatMapStringsSep "・" (h: "${opt h}.label") badLabels
          } が、token の呼び名の形ではありません (書いた字は出しません)。
          英小文字・数字で始め、英小文字・数字・. - _ だけで 64 字までにしてください (token の接頭辞は使えない。書かなければ account を小文字化した値)。
          token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)。
        '';
      }
      {
        assertion = badItems == [ ];
        message = ''
          github.nix: ${
            lib.concatMapStringsSep "・" (h: "${opt h}.item") badItems
          } が、欄まで書いた 1Password の参照 (op://<vault の ID>/<項目の ID>/<欄の ID>。セクションがあれば
          op://<vault>/<項目>/<セクション>/<欄>) の形ではありません (書いた字は出しません)。
          pjp-op-ref が出す ID の形の参照を書くか、分かるまで null にしてください。token の値そのものを書いたのなら、その行を消して、token を作り直してください
          (commit した値は履歴に残ります)。
        '';
      }
    ];
}
