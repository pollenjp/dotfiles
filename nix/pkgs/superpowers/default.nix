# superpowers (obra/superpowers) の skill。Antigravity (agy) と Codex CLI の skill の置き場 (~/.gemini/config/skills・~/.codex/skills) に
# 張る (home/modules/agy.nix・codex.nix)。Claude Code には公式の plugin (bootstrap-claude-plugins.sh) が入れるので、ここは使わない。
#
# 版・commit・zip の sha256・配る skill の名前は隣の release.json (Windows の runner の手順 agy-superpowers・codex-superpowers も読む 1 か所)。
# 配布物は GitHub の tag の zip で、中身は最上位の superpowers-<版>/ の下に repo の全体。$out/skills/<名前>/ に skill の dir をそのまま写し
# (本文は書き換えない。upstream の skill は道具に中立で、using-superpowers の references/{antigravity,codex}-tools.md が読み替えの表)、
# $out/LICENSE (MIT) を置く。
#
# build の中で確かめること (どれかが違えば落とす):
#   - zip の comment が release.json の rev (GitHub が tag の zip の comment に commit を入れる)
#   - superpowers-<版>/skills/ の下の dir の名前が、release.json の skills と同じ (版を上げて skill が増えた・減ったら、skills を直す)
#   - どの skill にも SKILL.md がある
#
# 版を上げるのは手で (nix/README.md の「superpowers を agy・Codex に配る」)。公開から 7 日 (nix/release-age.nix の minimumReleaseAgeDays)
# たった版を選び、Claude Code の plugin の版と揃える。
{
  lib,
  stdenvNoCC,
  fetchurl,
  unzip,
}:

let
  pin = lib.importJSON ./release.json;
in
stdenvNoCC.mkDerivation {
  pname = "superpowers-skills";
  inherit (pin) version;

  src = fetchurl {
    url = "https://github.com/obra/superpowers/archive/refs/tags/v${pin.version}.zip";
    inherit (pin) sha256;
  };

  nativeBuildInputs = [ unzip ];

  wantRev = pin.rev;
  wantSkills = lib.concatStringsSep "\n" pin.skills;

  dontUnpack = true;
  dontConfigure = true;
  dontBuild = true;
  dontFixup = true;

  installPhase = ''
    runHook preInstall

    have_rev=$(unzip -z "$src" | tail -n 1 | tr -d '[:space:]')
    if [[ $have_rev != "$wantRev" ]]; then
      echo "zip の comment の commit ($have_rev) が release.json の rev ($wantRev) と違う" >&2
      exit 1
    fi

    mkdir x
    unzip -q "$src" -d x
    top="x/superpowers-$version"
    if [[ ! -d $top/skills ]]; then
      echo "zip に superpowers-$version/skills/ が無い" >&2
      exit 1
    fi

    have_skills=$(cd "$top/skills" && find . -mindepth 1 -maxdepth 1 -type d -printf '%f\n' | LC_ALL=C sort)
    want_skills=$(printf '%s\n' "$wantSkills" | LC_ALL=C sort)
    if [[ $have_skills != "$want_skills" ]]; then
      echo "zip の skill の名前が release.json の skills と違う:" >&2
      diff <(printf '%s\n' "$want_skills") <(printf '%s\n' "$have_skills") >&2 || true
      exit 1
    fi

    mkdir -p "$out/skills"
    while IFS= read -r name; do
      if [[ ! -f $top/skills/$name/SKILL.md ]]; then
        echo "skills/$name に SKILL.md が無い" >&2
        exit 1
      fi
      cp -R "$top/skills/$name" "$out/skills/$name"
    done <<<"$want_skills"
    cp "$top/LICENSE" "$out/LICENSE"

    runHook postInstall
  '';

  passthru = {
    inherit (pin) skills rev;
  };

  meta = {
    description = "superpowers の skill (obra/superpowers の skills/。agy と Codex CLI に配る)";
    homepage = "https://github.com/obra/superpowers";
    license = lib.licenses.mit;
    platforms = lib.platforms.all;
  };
}
