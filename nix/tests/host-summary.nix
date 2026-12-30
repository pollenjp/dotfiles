# ホストの要約 (nix/lib/host-summary/。mkHome が hostSummary として足す) を、評価時に確かめる (ADR 057・093・109)。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、CI の
# `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。flake.nix の checks (host-summary-state) から呼ぶ。
# 図を描く JS (page.js) の並び・配置・囲みは、node のテスト (host-summary-page.test.mjs) が見る。
#
# ## 確かめること
#
#   - どこで決まったか: グループを書かないホストのグループは「選んでいない」(unset) で minimum。道具の値はグループの既定 (group)・
#     ホストのファイル (host)・dotfiles-private の nix/shared/ の module (shared)・従う道具 (follows。linger は herdrCore) のどれか
#   - 既定 (道具を何も書かなかったときの値。グループと環境はホストのまま): minimum のホストで足した道具の既定は off、minimum の道具は on。
#     all のホストでも、環境 (WSL か・Linux か) が合わない道具の既定は off
#   - 「–」(効かない): all で環境が合わない道具 (WSL でない Linux の WSL だけの道具と SSH の中継) と、ホストで on にしたのに効く条件が
#     合わない道具 (claude を書かないホストの T3 Code) は「–」で、合わない条件の文を持つ。Windows の道具 (windowsXxx) は Nix のホストの
#     ページに出ない (Windows のホストのページだけ)。グループに入らない
#     道具の off は「–」でない
#   - 図の列: Nix のホストは基本の道具 (base)・minimum の道具の switch (min)・all の道具 2 列 (a1・a2)。Windows のホストは Windows の道具の列
#     (win。Windows の Chrome (windowsChrome) もここ) も持つ。どの道具も 1 つの列にだけ出て、箱に出す短い名前を
#     持つ。groups.nix の runnerTools は全部が表の道具か runner だけの道具 (runnerOnlyTools) で、runner の印と runner だけの道具の数の和
#   - pages (setup.sh が比べる 1 台ぶん) は nix/<名前>.md と nix/html/<名前>.html だけで、files (summaries が書く全部) の同じ
#     ファイルと 1 字も違わない
#   - md は h1 (code span のホスト名) から始まり、3 行目が HTML 版の跡の行 (Notion に写す道具が h1 の下に行を足せるように)、
#     ホストの値のファイルへの相対のリンク・グループと環境・ホストで決めた値・効かない道具の理由・生成物の断り (末尾) を持つ
#   - HTML 版は doctype と charset から始まる 1 ファイルで、外のファイルを読まない。#data の JSON は < を逃がしてあり、読み直すと
#     タブ (このホスト・既定・重ねて比べる)・領域 (minimum ⊂ all)・列・基本の道具と表の全部の道具・option の頭 (dotfiles.) を持つ。
#     リンクは新しいタブで開く GitHub の URL
#   - winData: グループ・[tools] の上書き (host) とグループの既定 (group)・効く条件 (opReasonSshRelay は onePassword と pjpPrivateRepos、
#     pjpPrivateRepos は windowsGh) で効かない道具・runner の道具だけ (runner だけが読む pjpPrivateRepos・windowsGh の行は最後)・図に描けない値
#     (やめた設定 [runner] enable の印・鍵の本数とコメント (鍵そのものは出さない)・ユーザー・送り元の数・Tailscale の無人運転のポリシーを書くか (グループ all
#     でも、書かなければ書かない)・pjp mq の release 専用ワーカーの値 (書いたホストにだけ出す。3 つのどれかが無ければ止める)・ログオンのときに hc の core を起こすか・
#     SSH の会話から起こせるか (true のホストにだけ出す。windowsHerdr が off なら止める))。group を書かないホストは minimum で unset。やめたグループ
#     (company など)・知らないグループ・知らない道具・bool でない道具の値と、runner の止める条件 (groups.nix の runnerDeps) の要る道具が
#     off なのにそれが要る道具が on のホスト (pjpPrivateRepos が off で privateSkills・opReasonSshRelay が on、windowsGh が off で
#     pjpPrivateRepos が on。all に pjpPrivateRepos = false や windowsGh = false だけを書いたホストも。herdrHub が on で windowsClaudeCode か
#     windowsHerdr が off。windowsAgy が on で windowsChrome が off (minimum の既定の off も)) は評価で止める。herdrHub は pjpPrivateRepos が off でも、windowsClaudeCode と windowsHerdr が on なら止めない。
#     図の領域の値は、minimum がいつも on、all はグループが all のときだけ on
#   - files: 入口 (README.md と html/hosts.html)・Nix と Windows のホストのページを出し、入口の表で同じ PC (@ の後ろを小文字で比べる)
#     の Nix と Windows のホストを結ぶ。入口の図は Nix と Windows の 2 つで、重ねるタブは 2 台以上のときだけ。ホストが 0 台でも
#     README.md と html/hosts.html だけを出す (「ありません」)
#   - 名前に空白を含むホスト (Windows のユーザー名の空白が、runner の読むファイル名に入る): md のリンク先 (HTML 版の跡の行・ホストの
#     値・入口の表のホストのページ) と HTML 版の href (blob の URL) は空白を %20 にし、@ はそのまま。リンクの字 (h1・リンクの字・
#     code) は空白のまま。files の md のリンク先と HTML 版の href に空白は無い (GitHub でも Notion に写す道具でもリンクになる)
#   - line はグループと環境を 1 行にし、text は効かない道具に合わない条件を添える
{
  lib,
  pkgs,
  mkHome,
  system,
  hostSummary,
  privateHosts,
  windowsHosts,
  windowsGroups,
}:

let
  groups = import ../lib/groups.nix;

  hostWith =
    args:
    mkHome (
      {
        username = "tester";
        inherit system;
      }
      // args
    );
  dataOf = args: (hostWith args).hostSummary.data;
  rowOf = d: key: builtins.head (builtins.filter (r: r.key == key) d.tools);

  wslWin = {
    enable = true;
    windowsUserName = "tester";
  };
  unset = dataOf { };
  # all を選んだホスト (WSL・WSL でない Linux)
  allWsl = dataOf {
    group = "all";
    wsl = wslWin;
    notion.profile = "personal";
  };
  allLinux = dataOf {
    group = "all";
    notion.profile = "personal";
  };
  # claude を書かないのに T3 Code を on にしたホスト (効かない。T3 Code は Linux だけなので Linux で組む)
  t3NoClaude = {
    system = "x86_64-linux";
    group = "minimum";
    modules = [ { dotfiles.t3Code.enable = true; } ];
  };
  t3NoClaudeData = dataOf t3NoClaude;

  # ホストのファイルと shared/ (fixtures/host-summary) から組み立てた、minimum に道具を足したホスト
  private = privateHosts ./fixtures/host-summary;
  carol = private."carol@three";
  carolData = carol.hostSummary.data;
  carolPages = carol.hostSummary.pages "carol@three";
  carolMd = carolPages.nix."carol@three.md";
  carolHtml = carolPages.nix.html."carol@three.html";

  # Windows のホスト (fixtures/host-summary/win-hosts)
  winHosts = windowsHosts ./fixtures/host-summary/win-hosts;
  dave = hostSummary.winData windowsGroups "dave@three" winHosts."dave@three";
  erin = hostSummary.winData windowsGroups "erin@four" winHosts."erin@four";
  throws = v: !(builtins.tryEval (builtins.deepSeq v true)).success;

  files = hostSummary.files {
    hosts = private;
    inherit winHosts windowsGroups;
  };

  # HTML 版の #data の JSON
  dataOfHtml =
    html:
    builtins.fromJSON (
      builtins.head (
        lib.splitString "</script>" (
          builtins.elemAt (lib.splitString ''<script type="application/json" id="data">'' html) 1
        )
      )
    );
  carolFig = builtins.head (dataOfHtml carolHtml).figures;
  daveFig = builtins.head (dataOfHtml files.win.html."dave@three.html").figures;
  indexFigs = (dataOfHtml files.html."hosts.html").figures;
  lines = s: lib.splitString "\n" s;
  # nixpkgs の lib.hasInfix は builtins.match ".*...*" (std::regex) を使うため、
  # 96KB を超える HTML 文字列では既定の 8MB スタックで stack overflow する。
  # replaceStrings の反復検索に置き換えて O(1) スタックにする。
  hasInfix =
    needle: haystack: needle == "" || builtins.replaceStrings [ needle ] [ "" ] haystack != haystack;
  hrefs =
    html:
    builtins.filter (s: s != "") (
      map (x: builtins.head (lib.splitString "\"" x)) (builtins.tail (lib.splitString "href=\"" html))
    );
  # md のリンク先 (`](` の後ろから `)` まで)
  mdDests =
    md: map (x: builtins.head (lib.splitString ")" x)) (builtins.tail (lib.splitString "](" md));
  # files の葉 (docs/hosts/ からの path と中身)
  leaves =
    prefix: attrs:
    lib.concatLists (
      lib.mapAttrsToList (
        n: v:
        if builtins.isString v then
          [
            {
              path = prefix + n;
              text = v;
            }
          ]
        else
          leaves "${prefix}${n}/" v
      ) attrs
    );
  mdFiles = builtins.filter (f: lib.hasSuffix ".md" f.path) (leaves "" files);
  htmlFiles = builtins.filter (f: lib.hasSuffix ".html" f.path) (leaves "" files);

  # 名前に空白を含む Windows のホスト (fixtures/host-summary/win-hosts/Frank Example@three.toml)
  frankMd = files.win."Frank Example@three.md";
  frankHtml = files.win.html."Frank Example@three.html";

  cases = [
    {
      name = "グループを書かないホストのグループは「選んでいない」(unset) で minimum、line にもそう出る";
      ok =
        unset.group == {
          value = "minimum";
          source = "unset";
        }
        && hasInfix "選んでいない" ((hostWith { }).hostSummary.line);
    }
    {
      name = "道具の値は、グループの既定 (group)・ホストのファイル (host)・nix/shared/ (shared)・従う道具 (follows) で決まる";
      ok =
        (rowOf unset "claude").source == "group"
        && !(rowOf unset "claude").value
        && (rowOf unset "cleanup").source == "group"
        && (rowOf unset "cleanup").value
        && carolData.group.source == "host"
        && (rowOf carolData "ntn").source == "host"
        && (rowOf carolData "ntn").value
        && (rowOf carolData "privateSkills").source == "host"
        && (rowOf carolData "cleanup").source == "shared"
        && (rowOf carolData "cleanup").value == false
        && (rowOf carolData "linger").source == "follows"
        && (rowOf carolData "linger").follows == "herdrCore.enable"
        && (rowOf allLinux "claude").source == "group"
        && (rowOf allLinux "claude").value;
    }
    {
      name = "既定: minimum のホストで足した道具の既定は off、minimum の道具は on。all でも環境が合わない道具の既定は off";
      ok =
        (rowOf carolData "ntn").default == false
        && !(rowOf carolData "ntn").defaultEffective
        && (rowOf carolData "claude").default == false
        && (rowOf carolData "cleanup").default
        && (rowOf allWsl "opReasonSshRelay").default
        && (rowOf allWsl "exeExecTrace").default
        && !(rowOf allLinux "opReasonSshRelay").default
        && (rowOf allLinux "opReasonSshRelay").defaultBlocked
        && !(rowOf allLinux "exeExecTrace").default
        && !(builtins.any (r: r.key == "windowsClaudeCode") allWsl.tools);
    }
    {
      name = "all で環境が合わない道具と、ホストで on にしたのに環境が合わない道具は「–」で、合わない条件の文を持つ";
      ok =
        (rowOf allLinux "opReasonSshRelay").blocked
        && (rowOf allLinux "opReasonSshRelay").envOff == [ "WSL でない" ]
        && (rowOf allLinux "exeExecTrace").blocked
        && (rowOf allLinux "exeExecTrace").envOff == [ "WSL でない" ]
        && !(rowOf allWsl "opReasonSshRelay").blocked
        && (rowOf allWsl "opReasonSshRelay").effective
        && (rowOf t3NoClaudeData "t3Code").value
        && (rowOf t3NoClaudeData "t3Code").blocked
        && (rowOf t3NoClaudeData "t3Code").source == "host"
        && (rowOf t3NoClaudeData "t3Code").requiresOff == [ "claude.enable" ]
        && !(rowOf unset "claude").blocked
        && !(rowOf carolData "ntn").blocked;
    }
    {
      name = "図の列は Nix のホストが base・min・a1・a2、Windows のホストは win も持ち、どの道具も短い名前を持つ。runnerTools は表の道具か runner だけの道具で、runner の印と runner だけの道具の数の和";
      ok =
        map (c: c.id) carolFig.columns == [
          "base"
          "min"
          "a1"
          "a2"
        ]
        && builtins.elem "claude" (builtins.elemAt carolFig.columns 2).tools
        &&
          (builtins.elemAt carolFig.columns 1).tools == [
            "osCaBundle"
            "cleanup"
          ]
        &&
          map (c: c.id) daveFig.columns == [
            "base"
            "a1"
            "a2"
            "win"
            "winAll"
          ]
        && builtins.elem "windowsNtn" (builtins.elemAt daveFig.columns 3).tools
        && builtins.elem "windowsChrome" (builtins.elemAt daveFig.columns 3).tools
        && builtins.elem "windowsClaudeDesktop" (builtins.elemAt daveFig.columns 4).tools
        && builtins.elem "windowsCuaDriver" (builtins.elemAt daveFig.columns 4).tools
        && builtins.elem "windowsOneDriveRemoval" (builtins.elemAt daveFig.columns 4).tools
        && builtins.elem "windowsPjpd" (builtins.elemAt daveFig.columns 3).tools
        &&
          builtins.all
            (
              fig:
              let
                placed = lib.concatMap (c: c.tools) fig.columns;
              in
              builtins.length placed == builtins.length (lib.unique placed)
            )
            [
              carolFig
              daveFig
            ]
        && builtins.all (r: r.short != "") carolData.tools
        && builtins.all (r: r.short != "") dave.tools
        && builtins.all (
          k: builtins.any (t: t.key == k) (groups.tools ++ groups.runnerOnlyTools)
        ) groups.runnerTools
        &&
          builtins.length (builtins.filter (t: t.runner) groups.tools)
          + builtins.length groups.runnerOnlyTools == builtins.length groups.runnerTools;
    }
    {
      name = "pages は nix/<名前>.md と nix/html/<名前>.html だけで、files の同じファイルと同じ";
      ok =
        builtins.attrNames carolPages == [ "nix" ]
        &&
          builtins.attrNames carolPages.nix == [
            "carol@three.md"
            "html"
          ]
        && builtins.attrNames carolPages.nix.html == [ "carol@three.html" ]
        && files.nix."carol@three.md" == carolMd
        && files.nix.html."carol@three.html" == carolHtml;
    }
    {
      name = "md は h1 から始まり 3 行目が HTML 版の跡の行で、ホストの値へのリンク・グループと環境・ホストで決めた値・効かない理由・生成物の断りを持つ";
      ok =
        builtins.elemAt (lines carolMd) 0 == "# `carol@three`"
        && builtins.elemAt (lines carolMd) 1 == ""
        && builtins.elemAt (lines carolMd) 2 == "🌐 [HTML 版: carol@three の道具](./html/carol@three.html)"
        && hasInfix "[`nix/hosts/carol@three.nix`](../../../nix/hosts/carol@three.nix)" carolMd
        && hasInfix "- グループ: `minimum` (ホストで選んだ) · 環境: WSL\n" carolMd
        && hasInfix "- 入る道具: 4 / 22 (ほかに基本の道具 (switch なし) が 10 個いつも入る)\n" carolMd
        && hasInfix "ntn (Notion の CLI) on" carolMd
        && hasInfix "dotfiles-private の `nix/shared/` で決めた値: 使わない store path・mise の版の掃除 off" carolMd
        && !(hasInfix "効かない道具" carolMd)
        &&
          hasInfix
            "- 効かない道具 (値は on か、グループに入るが、そのマシンで効かない): T3 Code (t3 と t3code.service) (`dotfiles.claude.enable` が off)"
            ((hostWith t3NoClaude).hostSummary.pages "tester@box").nix."tester@box.md"
        && lib.hasSuffix "skill pjp-dotfiles-register-host)。\n" carolMd
        && !(hasInfix "<!--" carolMd);
    }
    {
      name = "HTML 版は doctype と charset から始まる 1 ファイルで、外のファイルを読まず、リンクは新しいタブで開く GitHub の URL";
      ok =
        lib.hasPrefix "<!doctype html>\n<html lang=\"ja\">\n<head>\n<meta charset=\"utf-8\">" carolHtml
        && !(hasInfix "<script src" carolHtml)
        && !(hasInfix "<link " carolHtml)
        && !(hasInfix "@@" carolHtml)
        && builtins.all (h: lib.hasPrefix "https://github.com/pollenjp/" h) (hrefs carolHtml)
        &&
          builtins.length (lib.splitString "target=\"_blank\" rel=\"noopener\"" carolHtml)
          == builtins.length (hrefs carolHtml) + 1
        && hasInfix "https://github.com/pollenjp/dotfiles-private/blob/main/nix/hosts/carol@three.nix" carolHtml;
    }
    {
      name = "#data の JSON は < を逃がしてあり、タブ・領域・基本の道具と表の全部の道具・dotfiles. の頭の option を持つ";
      ok =
        !(hasInfix "</" (
          builtins.head (
            lib.splitString "</script>" (builtins.elemAt (lib.splitString ''id="data">'' carolHtml) 1)
          )
        ))
        &&
          map (v: v.id) carolFig.views == [
            "host"
            "default"
            "both"
          ]
        &&
          map (r: r.id) carolFig.regions == [
            "minimum"
            "almost"
            "all"
          ]
        &&
          builtins.length (builtins.attrNames carolFig.tools)
          == builtins.length groups.tools + builtins.length groups.base
        && carolFig.tools.ntn.option == "dotfiles.ntn.enable"
        && carolFig.tools.ntn.region == "almost"
        && carolFig.tools.git.base
        && carolFig.tools.git.region == "minimum"
        &&
          (builtins.elemAt carolFig.views 0).tools.ntn == {
            v = true;
            e = true;
            x = false;
            s = "host";
            t = "ホストのファイル";
            d = false;
            off = [ ];
          }
        && (builtins.elemAt carolFig.views 0).tools.git.s == "fixed"
        && (builtins.elemAt carolFig.views 0).regions.minimum.value
        && !(builtins.elemAt carolFig.views 0).regions.almost.value
        && !(builtins.elemAt carolFig.views 0).regions.all.value
        && (builtins.elemAt carolFig.views 1).tools.ntn.e == false;
    }
    {
      name = "winData: グループ・[tools] の上書き・グループの既定・効く条件 (onePassword・pjpPrivateRepos・windowsGh) と、runner の道具だけ (runner だけが読む pjpPrivateRepos・windowsGh も)";
      ok =
        dave.group == {
          value = "minimum";
          source = "host";
        }
        && (rowOf dave "windowsNtn").source == "host"
        && (rowOf dave "windowsNtn").effective
        && (rowOf dave "windowsNtn").default == false
        && (rowOf dave "windowsClaudeCode").source == "group"
        && !(rowOf dave "windowsClaudeCode").effective
        && !(rowOf dave "windowsClaudeCode").blocked
        && (rowOf dave "opReasonSshRelay").blocked
        &&
          (rowOf dave "opReasonSshRelay").requires == [
            "[tools] onePassword"
            "[tools] pjpPrivateRepos"
          ]
        && (rowOf dave "opReasonSshRelay").requiresOff == [ "[tools] onePassword" ]
        && (rowOf dave "windowsClaudeAccounts").requires == [ "[tools] windowsClaudeCode" ]
        && (rowOf dave "privateSkills").requires == [ "[tools] pjpPrivateRepos" ]
        &&
          (rowOf dave "privateSkills").requiresAny == [
            "[tools] windowsClaudeCode・[tools] windowsAgy・[tools] windowsCodex のいずれか"
          ]
        && (rowOf dave "herdrHub").requires == [ "[tools] windowsHerdr" ]
        &&
          (rowOf dave "herdrHub").requiresAny == [
            "[tools] windowsClaudeCode・[tools] windowsAgy・[tools] windowsCodex のいずれか"
          ]
        && (rowOf dave "devTracker").requires == [ "[tools] privateSkills" ]
        &&
          (rowOf dave "windowsAgy").requires == [
            "[tools] windowsChrome"
          ]
        && (rowOf dave "pjpPrivateRepos").source == "host"
        && (rowOf dave "pjpPrivateRepos").effective
        && (rowOf dave "pjpPrivateRepos").default == false
        && (rowOf dave "pjpPrivateRepos").option == "[tools] pjpPrivateRepos"
        && (rowOf dave "pjpPrivateRepos").requires == [ "[tools] windowsGh" ]
        && (rowOf dave "pjpPrivateRepos").requiresOff == [ ]
        && !(rowOf dave "pjpPrivateRepos").windows
        && (rowOf dave "windowsGh").source == "host"
        && (rowOf dave "windowsGh").effective
        && (rowOf dave "windowsGh").default == false
        && (rowOf dave "windowsGh").option == "[tools] windowsGh"
        && (rowOf dave "windowsGh").requires == [ ]
        && !(rowOf dave "windowsGh").windows
        &&
          map (r: r.key) dave.tools
          == builtins.filter (k: builtins.elem k groups.runnerTools) (map (t: t.key) groups.tools)
          ++ map (r: r.key) groups.runnerOnlyTools
        && dave.retiredRunnerEnable;
    }
    {
      name = "winData: 図に描けない値 (やめた設定 [runner] enable が残っていればその印・鍵の本数とコメントだけ・ユーザー・送り元の数・tailnet から開けるポートと送り元の数 (ポートの数の順)・Tailscale の無人運転のポリシーを書くか・pjp mq のワーカーの値・ログオンのときに hc の core を起こすか・SSH の会話から起こせるか)。group を書かなければ minimum で unset";
      ok =
        let
          vOf = d: k: (builtins.head (builtins.filter (x: hasInfix k x.k) d.extras)).v;
          v = vOf dave;
          # [tailscale] unattended は既定 true (opt-out)。書かなければ「書く」、false を明示したときだけ「書かない」
          unattended = hostSummary.winData windowsGroups "x@y" {
            group = "all";
            tailscale.unattended = true;
          };
          optOut = hostSummary.winData windowsGroups "x@y" {
            group = "all";
            tailscale.unattended = false;
          };
          allOnly = hostSummary.winData windowsGroups "x@y" { group = "all"; };
          # [mq.worker] は、書いたホストにだけ出す
          mq =
            worker:
            hostSummary.winData windowsGroups "x@y" {
              group = "all";
              mq = { inherit worker; };
            };
          worker = {
            cli = "claude";
            model = "claude-opus-5-6";
            effort = "high";
          };
          # [herdr] のキーは、true のものだけを出す (1 つでも true なら、windowsHerdr が on でなければ止める)
          herdr =
            windowsHerdr: keys:
            hostSummary.winData windowsGroups "x@y" {
              tools = { inherit windowsHerdr; };
              herdr = keys;
            };
          herdrRows = d: builtins.filter (x: hasInfix "[herdr]" x.k) d.extras;
          bothOff = {
            coreAtLogon = false;
            denySshCoreStart = false;
          };
        in
        lib.hasPrefix "書いてある" (v "[runner] enable")
        && v "authorizedKeys" == "1 本 (コメント: dave@example)"
        && !(hasInfix "AAAA" (builtins.toJSON dave))
        && v "allowUsers" == "dave"
        && v "allowFrom" == "1 個"
        && v "tailnetTcpPorts" == "8443 (送り元 2 個)・50000 (送り元 1 個)"
        && !(hasInfix "100.64.0.10" (v "tailnetTcpPorts"))
        && vOf erin "tailnetTcpPorts" == "書いていない (開けない)"
        && v "[tailscale] unattended" == "書く (always。効くのは windowsTailscale が効くとき)"
        && vOf allOnly "[tailscale] unattended" == "書く (always。効くのは windowsTailscale が効くとき)"
        && vOf unattended "[tailscale] unattended" == "書く (always。効くのは windowsTailscale が効くとき)"
        && vOf optOut "[tailscale] unattended" == "書かない (dotfiles が書いた値は外す)"
        && vOf (mq worker) "[mq.worker]" == "claude・claude-opus-5-6・high"
        &&
          vOf (mq {
            cli = "agy";
            level = "L2";
          }) "[mq.worker]" == "agy・L2"
        && vOf (mq { cli = "codex"; }) "[mq.worker]" == "codex"
        &&
          vOf (mq {
            cli = "claude";
            account = "work";
            level = "L3";
          }) "[mq.worker]" == "claude・アカウント work・L3"
        && builtins.all (w: throws (mq w).extras) [
          (builtins.removeAttrs worker [ "cli" ])
          (builtins.removeAttrs worker [ "effort" ])
          (worker // { level = "L2"; })
          (worker // { account = "claude-work"; })
        ]
        && !(builtins.any (x: hasInfix "[mq.worker]" x.k) allOnly.extras)
        && vOf (herdr true { coreAtLogon = true; }) "[herdr] coreAtLogon" == "起こす (普段の権限の task で)"
        &&
          vOf (herdr true { denySshCoreStart = true; }) "[herdr] denySshCoreStart" == "起こせない (状態のフォルダの権限で断る)"
        &&
          map (d: builtins.length (herdrRows d)) [
            (herdr true { coreAtLogon = true; })
            (herdr true { denySshCoreStart = true; })
            allOnly
            (herdr true bothOff)
            (herdr false bothOff)
          ] == [
            1
            1
            0
            0
            0
          ]
        && builtins.all (keys: throws (herdr false keys)) [
          { coreAtLogon = true; }
          { denySshCoreStart = true; }
        ]
        &&
          erin.group == {
            value = "minimum";
            source = "unset";
          }
        && (rowOf erin "windowsTypeClipboard").source == "host"
        && !erin.retiredRunnerEnable
        && !erin.retiredWindowsVsCode
        && !(builtins.any (x: hasInfix "[runner]" x.k) erin.extras)
        && !(builtins.any (x: hasInfix "windowsVsCode" x.k) erin.extras)
        && (
          let
            retTrue = hostSummary.winData windowsGroups "x@y" { tools.windowsVsCode = true; };
            retFalse = hostSummary.winData windowsGroups "x@y" { tools.windowsVsCode = false; };
          in
          retTrue.retiredWindowsVsCode
          && retFalse.retiredWindowsVsCode
          && lib.hasPrefix "書いてある" (vOf retTrue "[tools] windowsVsCode")
          && lib.hasPrefix "書いてある" (vOf retFalse "[tools] windowsVsCode")
        );
    }
    {
      name = "Windows のホストの図の領域は、minimum がいつも on、almost は almost・all で on、all はグループが all のときだけ on";
      ok =
        let
          host = builtins.head (builtins.head (dataOfHtml files.win.html."dave@three.html").figures).views;
          almostHost =
            (hostSummary.winPages "x@y" (hostSummary.winData windowsGroups "x@y" { group = "almost"; }))
            .win.html."x@y.html";
          almostView = builtins.head (builtins.head (dataOfHtml almostHost).figures).views;
          allHost =
            (hostSummary.winPages "x@y" (hostSummary.winData windowsGroups "x@y" { group = "all"; }))
            .win.html."x@y.html";
          allView = builtins.head (builtins.head (dataOfHtml allHost).figures).views;
        in
        host.regions.minimum.value
        && !host.regions.almost.value
        && !host.regions.all.value
        && host.tools.winAlways.s == "fixed"
        && almostView.regions.minimum.value
        && almostView.regions.almost.value
        && !almostView.regions.all.value
        && allView.regions.minimum.value
        && allView.regions.almost.value
        && allView.regions.all.value;
    }
    {
      name = "winData: やめたグループ・知らないグループ・知らない道具・bool でない道具の値と、止める条件の要る道具が off なのにそれが要る道具が on のホストは評価で止める";
      ok =
        throws (hostSummary.winData windowsGroups "x@y" { group = "company"; })
        && throws (hostSummary.winData windowsGroups "x@y" { group = "nope"; })
        && throws (hostSummary.winData windowsGroups "x@y" { tools.noSuchTool = true; })
        && throws (hostSummary.winData windowsGroups "x@y" { tools.windowsNtn = "yes"; })
        && throws (hostSummary.winData windowsGroups "x@y" { tools.pjpPrivateRepos = true; })
        && !(throws (hostSummary.winData windowsGroups "x@y" { tools.windowsGh = true; }))
        && throws (hostSummary.winData windowsGroups "x@y" { tools.privateSkills = true; })
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              privateSkills = true;
              pjpPrivateRepos = true;
              windowsGh = true;
            };
          }
        )
        && throws (hostSummary.winData windowsGroups "x@y" { tools.herdrHub = true; })
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              herdrHub = true;
              windowsClaudeCode = true;
            };
          }
        )
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              herdrHub = true;
              windowsHerdr = true;
            };
          }
        )
        # windowsChrome は minimum の既定で off なので、書かなくても止まる
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              windowsAgy = true;
            };
          }
        )
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              windowsAgy = true;
              windowsChrome = false;
            };
          }
        )
        && !(throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              herdrHub = true;
              windowsAgy = true;
              windowsChrome = true;
              windowsHerdr = true;
            };
          }
        ))
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            group = "all";
            tools.pjpPrivateRepos = false;
          }
        )
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            group = "all";
            tools.windowsGh = false;
          }
        )
        && !(throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              privateSkills = true;
              pjpPrivateRepos = true;
              windowsGh = true;
              windowsCodex = true;
            };
          }
        ))
        && !(throws (
          hostSummary.winData windowsGroups "x@y" {
            group = "all";
            tools = {
              pjpPrivateRepos = false;
              privateSkills = false;
              devTracker = false;
              opReasonSshRelay = false;
            };
          }
        ))
        && !(throws (
          hostSummary.winData windowsGroups "x@y" {
            group = "all";
            tools = {
              windowsGh = false;
              pjpPrivateRepos = false;
              privateSkills = false;
              devTracker = false;
              opReasonSshRelay = false;
            };
          }
        ))
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            tools = {
              privateSkills = true;
              claudePrivateSkills = false;
              pjpPrivateRepos = true;
              windowsGh = true;
              windowsClaudeCode = true;
            };
          }
        )
        && throws (
          hostSummary.winData windowsGroups "x@y" {
            notion.profile = "personal";
            claude.notion.profile = "work";
          }
        );
    }
    {
      name = "files: 入口・Nix と Windows のホストのページを出し、入口の表で同じ PC の Nix と Windows のホストを結ぶ";
      ok =
        builtins.attrNames files == [
          "README.md"
          "html"
          "nix"
          "win"
        ]
        && builtins.attrNames files.html == [ "hosts.html" ]
        &&
          builtins.attrNames files.win == [
            "Frank Example@three.md"
            "dave@three.md"
            "erin@four.md"
            "html"
          ]
        && lib.hasPrefix "# 登録したホストの道具\n\n🌐 [HTML 版: 登録したホストの道具](./html/hosts.html)\n" files."README.md"
        &&
          hasInfix "| [`carol@three`](./nix/carol@three.md) | `minimum` (ホストで選んだ) | WSL | 4 / 22 |"
            files."README.md"
        && hasInfix "| [`dave@three`](./win/dave@three.md) |" files."README.md"
        && hasInfix "[`dave@three`](./win/dave@three.md) |\n" files."README.md"
        &&
          hasInfix "| [`erin@four`](./win/erin@four.md) | `minimum` (選んでいない。既定) | 1 / 53 |"
            files."README.md"
        && hasInfix "(書き方は dotfiles の `win/README.md` の「ホストの値」)" files.win."dave@three.md"
        &&
          hasInfix "- sshd に入れる鍵 ([sshd] authorizedKeys): 1 本 (コメント: dave@example)\n"
            files.win."dave@three.md";
    }
    {
      name = "入口の図は Nix と Windows の 2 つで、重ねるタブは 2 台以上のときだけ";
      ok =
        map (f: f.id) indexFigs == [
          "nix"
          "win"
        ]
        && map (v: v.kind) (builtins.head indexFigs).views == [ "host" ]
        &&
          map (v: v.kind) (builtins.elemAt indexFigs 1).views == [
            "host"
            "host"
            "host"
            "overlay"
          ]
        && (builtins.elemAt indexFigs 1).order == "count";
    }
    {
      name = "名前に空白を含むホスト: md と HTML 版のリンク先は空白を %20 にし (@ はそのまま)、リンクの字は空白のまま";
      ok =
        builtins.elemAt (lines frankMd) 0 == "# `Frank Example@three`"
        &&
          builtins.elemAt (lines frankMd) 2
          == "🌐 [HTML 版: Frank Example@three の道具 (Windows)](./html/Frank%20Example@three.html)"
        && hasInfix "[`win/hosts/Frank Example@three.toml`](../../../win/hosts/Frank%20Example@three.toml)" frankMd
        &&
          hasInfix "| [`Frank Example@three`](./win/Frank%20Example@three.md) | `minimum` (ホストで選んだ) |"
            files."README.md"
        &&
          hasInfix
            "| [`Frank Example@three`](./win/Frank%20Example@three.md)・[`dave@three`](./win/dave@three.md) |\n"
            files."README.md"
        && hasInfix ''<a href="https://github.com/pollenjp/dotfiles-private/blob/main/win/hosts/Frank%20Example@three.toml" target="_blank" rel="noopener"><code>win/hosts/Frank Example@three.toml</code></a>'' frankHtml
        &&
          hasInfix
            ''<a href="https://github.com/pollenjp/dotfiles-private/blob/main/docs/hosts/win/Frank%20Example@three.md" target="_blank" rel="noopener"><code>Frank Example@three</code></a>''
            files.html."hosts.html";
    }
    {
      name = "files の md のリンク先と HTML 版の href に空白は無い";
      ok =
        builtins.any (f: builtins.any (hasInfix "%20") (mdDests f.text)) mdFiles
        && builtins.all (f: builtins.all (u: !(hasInfix " " u)) (mdDests f.text)) mdFiles
        && builtins.any (f: builtins.any (hasInfix "%20") (hrefs f.text)) htmlFiles
        && builtins.all (f: builtins.all (u: !(hasInfix " " u)) (hrefs f.text)) htmlFiles;
    }
    {
      name = "ホストが 0 台でも、files は README.md と html/hosts.html だけを出す (「ありません」)";
      ok =
        let
          empty = hostSummary.files {
            hosts = { };
            inherit windowsGroups;
          };
        in
        builtins.attrNames empty == [
          "README.md"
          "html"
        ]
        && hasInfix "登録したホストはありません。" empty."README.md"
        && (dataOfHtml empty.html."hosts.html").figures == [ ];
    }
    {
      name = "line はグループと環境を 1 行にし、text は効かない道具に合わない条件を添える";
      ok =
        let
          # 作り物のホストは、この check の system で組む (aarch64-darwin では macOS)
          env = if lib.hasSuffix "-darwin" system then "macOS" else "Linux (WSL でない)";
        in
        (hostWith { group = "minimum"; }).hostSummary.line == "minimum (ホストで選んだ) · 環境: ${env}"
        && hasInfix "    T3 Code (t3 と t3code.service): – (claude.enable が off) (ホストのファイル) [t3Code.enable]" (hostWith t3NoClaude)
        .hostSummary.text
        && hasInfix "  環境: ${env}\n" (hostWith { }).hostSummary.text;
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "host-summary-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "host-summary-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
