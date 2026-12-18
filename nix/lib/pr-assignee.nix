# dotfiles.agents.prAssignee (このホストで PR を作るときの既定 Assignee。home/options.nix) から、
# ~/.local/state/dotfiles/pr-assignee.json の中身と、値を確かめる home-manager の assertions を作る。
#
#   valid <v>       null・"@me"・GitHub ユーザー名形式 (^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$) か
#   stateText <v>   pr-assignee.json の中身 (改行で終わる)。未設定時は {"assignee":null}、設定時は {"assignee":"<値>"}
#   assertions <v>  値の形を確かめる assertions の list
#
# Windows の runner (win/runner/src/host.rs の pr_assignee_ok・pr_assignee_json) も同じ規則で検証し、同じバイト列の JSON を書く
# (Linux の CI が win/runner/tests/claude_parity.rs で stateText と assertions を突き合わせる)。
{ lib }:

let
  githubUsernameOk =
    s:
    builtins.isString s
    && builtins.stringLength s <= 39
    && builtins.match "[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?" s != null;

  valid = v: v == null || v == "@me" || githubUsernameOk v;
in
{
  inherit valid;

  #   {"assignee":null} / {"assignee":"alice"}
  stateText =
    v:
    if valid v then
      builtins.toJSON { assignee = v; } + "\n"
    else
      throw "agents.nix: dotfiles.agents.prAssignee の形が違います (${builtins.toJSON v})";

  assertions = v: [
    {
      assertion = valid v;
      message = ''
        agents.nix: dotfiles.agents.prAssignee (${builtins.toJSON v}) は "@me" または GitHub ユーザー名形式 (英数字で始まり英数字で終わる、英数字と - のみ 1〜39 字) で書いてください。
      '';
    }
  ];
}
