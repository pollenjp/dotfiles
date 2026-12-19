// panel.json の欄の検査 (main.js の頭のコメントの「欄の検査」)。欄の決まり (隣の panel-schema.js。正は dotfiles の
// nix/pkgs/pjp-tools/crates/pjp-panel-schema/panel.schema.json) に照らし、誤りと警告を 1 つずつ返す。
//
// - 誤り (level "誤り"): 要る欄が無い・型が違う・知らない type の節 (知らない kind の mark も)。mod がその節や項目を出せない・中身が空になる
// - 警告 (level "警告"): 決まりに無い欄 (mod が読まずに捨てる欄)。mod が後で欄を足したとき、古い道具・古い mod で止まらないように誤りにしない
// - null の欄は無いとみる (要る欄なら「要る欄が無い」)
// - path は欄の場所: 欄は . でつなぎ、配列の要素は [<id>] (id が空でない字のオブジェクト) か [<何番目 (0 から)>]。全体は (全体)
//
// 出す行と順は Rust の pjp-panel-schema (pjp hub panel check・pjp mark hook stop) と同じ。どちらの試験も同じ見本
// (nix/pkgs/pjp-tools/crates/pjp-panel-schema/tests/cases.json) を読む。

const typeName = (v) => (v === null ? "null" : Array.isArray(v) ? "array" : typeof v);

const join = (path, key) => (path ? `${path}.${key}` : key);

const elemLabel = (el, i) => (el !== null && typeof el === "object" && !Array.isArray(el) && typeof el.id === "string" && el.id.trim() !== "" ? el.id.trim() : String(i));

// schema に照らして panel (JSON.parse した値) を確かめ、[{ level, path, msg }] を見つけた順に返す
export function checkPanel(schema, panel) {
  const out = [];
  const push = (level, path, msg) => out.push({ level, path, msg });
  const objects = schema?.objects ?? {};

  const checkValue = (spec, v, path) => {
    const types = String(spec.type ?? "").split("|");
    const got = typeName(v);
    if (!types.includes(got)) {
      push("誤り", path, `型が違う (${types.join(" か ")} のはず。今は ${got})`);
      return;
    }
    if (got !== "array" || !spec.of) return;
    v.forEach((el, i) => {
      const p = `${path}[${elemLabel(el, i)}]`;
      if (spec.of in objects) walk(spec.of, el, p);
      else if (!spec.of.split("|").includes(typeName(el))) push("誤り", p, `型が違う (${spec.of.split("|").join(" か ")} のはず。今は ${typeName(el)})`);
    });
  };

  const walk = (name, v, path) => {
    const spec = objects[name] ?? {};
    const got = typeName(v);
    if (got !== "object") {
      push("誤り", path, `型が違う (object のはず。今は ${got})`);
      return;
    }
    let fields = { ...(spec.fields ?? {}) };
    if (spec.tag) {
      const tag = spec.tag;
      const tv = v[tag];
      const tp = join(path, tag);
      if (tv === undefined || tv === null) {
        push("誤り", tp, "要る欄が無い");
        return;
      }
      if (typeof tv !== "string") {
        push("誤り", tp, `型が違う (string のはず。今は ${typeName(tv)})`);
        return;
      }
      const variants = spec.variants ?? {};
      if (!Object.prototype.hasOwnProperty.call(variants, tv)) {
        push("誤り", tp, `知らない ${tag} ${JSON.stringify(tv)} (${tag} は ${Object.keys(variants).join("・")})`);
        return;
      }
      fields = { ...fields, ...variants[tv] };
    }
    for (const [k, f] of Object.entries(fields)) {
      if (f.required && (v[k] === undefined || v[k] === null)) push("誤り", join(path, k), "要る欄が無い");
    }
    for (const [k, x] of Object.entries(v)) {
      const f = Object.prototype.hasOwnProperty.call(fields, k) ? fields[k] : null;
      if (!f) push("警告", join(path, k), `知らない欄 (${spec.name ?? name}の欄は ${Object.keys(fields).join("・")})`);
      else if (x !== null) checkValue(f, x, join(path, k));
    }
  };

  walk(schema?.root ?? "panel", panel, "");
  return out;
}

// 1 行の字 (「誤り sections[memo].items[m1].label: 要る欄が無い」)
export const problemLine = (p) => `${p.level} ${p.path || "(全体)"}: ${p.msg}`;

// panel の頭に出す行 (多すぎるとうるさいので、誤りを先に max 行まで。残りは数だけ)
export function problemBanner(problems, max = 3) {
  if (!Array.isArray(problems) || problems.length === 0) return [];
  const sorted = [...problems.filter((p) => p.level === "誤り"), ...problems.filter((p) => p.level !== "誤り")];
  const lines = sorted.slice(0, max).map((p) => `⚠ ${problemLine(p)}`);
  const rest = sorted.length - lines.length;
  if (rest > 0) lines.push(`⚠ ほか ${rest} 件 (ハブで pjp hub panel check <panel.json> を打つと全部出る)`);
  return lines;
}
