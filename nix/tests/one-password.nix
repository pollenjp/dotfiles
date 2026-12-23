# home/options.nix の dotfiles.onePassword.enable から作られる git の署名と ssh のラッパーを、
# 評価時に確かめる (ADR 022)。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (one-password-state) から呼ぶ。
#
# ## 確かめること
#
#   - 既定 (1Password 無し) では、署名の設定 (gpg.* / commit.gpgSign) もラッパーも書き出さない
#   - WSL でないマシンで有効にすると、署名は home-manager の既定 (openssh の ssh-keygen) が
#     SSH_AUTH_SOCK のエージェントで行い、ラッパーは置かない
#   - WSL で有効にすると、署名は Windows 側の op-ssh-sign-wsl.exe で、ssh / ssh-add のラッパーを置く
#   - 鍵の選び方 (gpg.ssh.defaultKeyCommand) は WSL とそれ以外で同じ
#   - 旧名 dotfiles.wsl.onePassword.enable も同じ設定になり、改名の警告が出る
#   - WSL で windowsUserName が無いと assertion が落ちる
#   - 作り物の 4 通り (非 WSL・1Password 無し / 非 WSL・有り / WSL・無し / WSL・有り) で、onePassword.enable は有りの 2 つ
#     だけ true。WSL で 1Password を使わないなら、署名の設定もラッパーも書き出さない (公開の登録簿には型と sandbox しか
#     無いので、実機の組み合わせは作り物で見る。ADR 027)
#   - skill と共通指示の <!-- @host: onePassword --> (pjp-render。lib/agent-render.nix) が onePassword.enable で出し分けられる: 有りの
#     ホストの CLAUDE.md と skill pjp-secrets は 1Password の文 (緩める話は無い)、無しのホストは努力義務の短い文 (op の手順は無い)。
#     pjp-secrets の references (op で項目を作る・直す手順) は有りのホストにだけ配り、無しのホストの SKILL.md は references を指さない。
#     render した中身は build の結果なので、この check の build で確かめる (下の built)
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

  ini = cfg: cfg.programs.git.iniContent;
  hasWrappers = cfg: cfg.home.file ? ".local/bin/ssh" && cfg.home.file ? ".local/bin/ssh-add";
  hasNoSigning = cfg: !(ini cfg ? gpg) && !((ini cfg).commit or { } ? gpgSign);

  opSshSignWsl = "/mnt/c/Users/alice/AppData/Local/Microsoft/WindowsApps/op-ssh-sign-wsl.exe";

  # 作り物の 4 通り (非 WSL・1Password 無し / 非 WSL・有り / WSL・無し / WSL・有り)
  none = configWith { };
  native = configWith { onePassword.enable = true; };
  wslNone = configWith { wsl.enable = true; };
  wsl = configWith {
    wsl = {
      enable = true;
      windowsUserName = "alice";
    };
    onePassword.enable = true;
  };
  oldName = configWith {
    wsl = {
      enable = true;
      windowsUserName = "alice";
      onePassword.enable = true;
    };
  };
  # home-manager は assertion が落ちていると config を読んだ時点で throw する
  # ("Failed assertions")。評価で止まれば success が false になる
  wslNoName =
    builtins.tryEval
      (configWith {
        wsl.enable = true;
        onePassword.enable = true;
      }).home.username;

  enabled = cfg: cfg.dotfiles.onePassword.enable;

  # Claude Code を入れたホストの 1Password 有り・無し (<!-- @host: onePassword --> の出し分け)
  claudeOn = configWith {
    claude.enable = true;
    onePassword.enable = true;
  };
  claudeOff = configWith { claude.enable = true; };
  # render した CLAUDE.md と skill pjp-secrets (build の結果。中身は built で確かめる)
  claudeMd = cfg: cfg.home.file.".claude/CLAUDE.md".source;
  secretsSkill = cfg: cfg.home.file.".claude/skills/pjp-secrets/SKILL.md".source;
  secretsRefs = cfg: cfg.home.file.".claude/skills/pjp-secrets/references".source;

  cases = [
    {
      name = "既定では署名の設定を書き出さない";
      ok = hasNoSigning none;
    }
    {
      name = "既定ではラッパーを置かない";
      ok = !(none.home.file ? ".local/bin/ssh");
    }
    {
      name = "WSL でないマシンの署名は ssh 形式で、commit と tag を既定で署名する";
      ok = (ini native).gpg.format == "ssh" && (ini native).commit.gpgSign && (ini native).tag.gpgSign;
    }
    {
      name = "WSL でないマシンの署名のプログラムは openssh の ssh-keygen";
      ok = (ini native).gpg.ssh.program == lib.getExe' pkgs.openssh "ssh-keygen";
    }
    {
      name = "WSL でないマシンにはラッパーを置かない";
      ok = !(native.home.file ? ".local/bin/ssh") && !(native.home.file ? ".local/bin/ssh-add");
    }
    {
      name = "WSL の署名のプログラムは op-ssh-sign-wsl.exe";
      ok = (ini wsl).gpg.ssh.program == opSshSignWsl;
    }
    {
      name = "WSL には ssh / ssh-add のラッパーを置く";
      ok = hasWrappers wsl;
    }
    {
      name = "鍵の選び方は WSL とそれ以外で同じで、Signing を含む鍵を選ぶ";
      ok =
        (ini native).gpg.ssh.defaultKeyCommand == (ini wsl).gpg.ssh.defaultKeyCommand
        && lib.hasInfix "Signing" (ini native).gpg.ssh.defaultKeyCommand;
    }
    {
      name = "旧名 wsl.onePassword.enable でも WSL と同じ署名とラッパーになる";
      ok = (ini oldName).gpg.ssh.program == opSshSignWsl && hasWrappers oldName;
    }
    {
      name = "旧名を使うと改名の警告が出る";
      ok = builtins.any (w: lib.hasInfix "dotfiles.wsl.onePassword.enable" w) oldName.warnings;
    }
    {
      name = "新しい名前だけなら改名の警告は出ない";
      ok = !(builtins.any (w: lib.hasInfix "dotfiles.wsl.onePassword.enable" w) wsl.warnings);
    }
    {
      name = "WSL で windowsUserName が無いと assertion で評価が止まる";
      ok = !wslNoName.success;
    }
    {
      name = "作り物の 4 通りで、1Password を使うのは非 WSL・有りと WSL・有りだけ";
      ok = !(enabled none) && enabled native && !(enabled wslNone) && enabled wsl;
    }
    {
      name = "WSL で 1Password を使わないなら、署名の設定もラッパーも書き出さない";
      ok = hasNoSigning wslNone && !(wslNone.home.file ? ".local/bin/ssh");
    }
  ];

  # render した中身 (build の結果) の確かめ。script が 0 で終われば通る
  built = [
    {
      name = "1Password 有りのホストの CLAUDE.md と pjp-secrets は 1Password の文で、緩める話は無い";
      script = "grep -qF '値は 1Password に置き' ${claudeMd claudeOn} && ! grep -qF 努力義務 ${claudeMd claudeOn} && grep -qF pjp-op-env ${secretsSkill claudeOn} && ! grep -qF 努力義務 ${secretsSkill claudeOn}";
    }
    {
      name = "1Password 無しのホストの CLAUDE.md と pjp-secrets は努力義務の文で、op の手順は無い";
      script = "grep -qF 努力義務 ${claudeMd claudeOff} && ! grep -qF op:// ${claudeMd claudeOff} && grep -qF 努力義務 ${secretsSkill claudeOff} && ! grep -qF pjp-op-env ${secretsSkill claudeOff} && ! grep -qF @host ${secretsSkill claudeOff}";
    }
    {
      name = "pjp-secrets の references は、1Password 有りのホストに全部配り、無しのホストには 1 つも配らず SKILL.md からも指さない";
      script = ''test "$(ls ${secretsRefs claudeOn})" = "$(ls ${../files/claude/skills/pjp-secrets/references})" && test -z "$(ls -A ${secretsRefs claudeOff})" && ! grep -qF references ${secretsSkill claudeOff}'';
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "one-password-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "one-password-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  ${lib.concatMapStrings (c: ''
    if { ${c.script}
    }; then
      echo ${lib.escapeShellArg "ok   ${c.name}"}
    else
      echo ${lib.escapeShellArg "FAIL ${c.name}"} >&2
      exit 1
    fi
  '') built}
  touch $out
''
