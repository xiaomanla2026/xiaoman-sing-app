import React, { useEffect, useState } from 'react';
import { post, type StudioState } from './shared';

// 只留常用的几种；值必须与 UVR6 CLI 的 --algorithm 名称一致
const ALGS: Array<{ value: string; label: string }> = [
  { value: 'Max Spec/Min Spec', label: '推荐 · 人声更清楚（默认）' },
  { value: 'Average/Average', label: '平均 · 更自然柔和' },
  { value: 'Max Spec/Max Spec', label: '保留最多细节（可能带点杂音）' },
  { value: 'Min Spec/Min Spec', label: '最保守 · 更干净（可能偏闷）' },
];
const archOf = (method: string) => method === 'vr' ? 'VR Arc' : method === 'demucs' ? 'Demucs' : 'MDX-Net';

export function Uvr6Panel({ s, reload }: { s: StudioState; reload: () => void }) {
  const cli = (s.paths?.uvr6Cli ?? '').trim();
  const modelsDir = s.pathDefaults?.uvr6ModelsDir || '';
  // 合奏候选：已装的 UVR6 主分离模型；多轨模型（4stem/6stem）不参与 Vocals/Instrumental 合奏
  const multi = new Set((s.models ?? [])
    .filter((m) => (m as { uvr6Model?: string }).uvr6Model && /multi-stem/i.test(m.note || ''))
    .map((m) => `${archOf((m as { uvr6Method?: string }).uvr6Method || 'mdx')}: ${(m as { uvr6Model?: string }).uvr6Model}`));
  const candidates = (s.uvrModels ?? [])
    .filter((m) => m.use === 'separate')
    .map((m) => ({ name: m.name, tag: `${archOf(m.method)}: ${m.name}` }))
    .filter((m) => !multi.has(m.tag));
  const savedKey = (s.uvr6EnsembleModels ?? []).join('\n') + '|' + (s.uvr6EnsembleAlgorithm ?? '');
  const [sel, setSel] = useState<string[]>(s.uvr6EnsembleModels ?? []);
  const [alg, setAlg] = useState(s.uvr6EnsembleAlgorithm || 'Max Spec/Min Spec');
  const [note, setNote] = useState('');
  // 只在已保存的值变化时同步（设置页每 2 秒轮询一次，数组每次都是新引用，不能直接当依赖，否则勾选会被冲掉）
  useEffect(() => {
    setSel(s.uvr6EnsembleModels ?? []);
    setAlg(s.uvr6EnsembleAlgorithm || 'Max Spec/Min Spec');
  }, [savedKey]);
  const toggle = (tag: string) => setSel((cur) => cur.includes(tag) ? cur.filter((x) => x !== tag) : [...cur, tag]);
  const save = () => {
    setNote('在存……');
    const models = candidates.map((c) => c.tag).filter((t) => sel.includes(t));
    void post('settings', { uvr6EnsembleModels: models, uvr6EnsembleAlgorithm: alg }).then((r) => {
      if (r.ok) { setNote(models.length >= 2 ? `合奏已启用：${models.length} 个模型，下一首学歌生效` : '已保存：主分离用单个模型'); reload(); }
      else setNote(r.error ?? '没存上');
    });
  };
  const active = (s.uvr6EnsembleModels ?? []).length >= 2;
  const enough = candidates.length >= 2;
  const savedAlg = s.uvr6EnsembleAlgorithm || 'Max Spec/Min Spec';
  return (
    <div style={{ marginTop: 10 }}>
      <div className="xm-panel-h" style={{ marginTop: 4 }}>
        <span>UVR6 推理</span>
        <span className="xm-sub" style={{ margin: 0 }}>插件内置，不用装 UVR6</span>
      </div>
      <div className="xm-sub">主分离、拆主唱、去混响走 UVR6；在下面 <b>链路步骤</b> 里选模型，架构自动识别。</div>
      <div className="xm-sub" style={{ marginTop: 4 }}>推理：<code>{cli || '插件内置（学歌环境）'}</code>　模型目录：<code>{modelsDir || 'UVR6 自带 models'}</code></div>
      <div className="xm-panel-h" style={{ marginTop: 14 }}>
        <span>主分离合奏（Ensemble）</span>
        <span className="xm-sub" style={{ margin: 0 }}>{active ? `当前：${(s.uvr6EnsembleModels ?? []).length} 个模型合奏中` : '当前：未启用'}</span>
      </div>
      {!enough ? (
        <div className="xm-sub">
          <b>合奏要两个以上「主分离模型」同时上。</b>本机现在只装了一个可合奏的主分离模型{candidates.length ? `（${candidates.map((c) => c.name).join('、')}）` : ''}——去「模型」页再下一个主分离模型（比如 xlance_vox_mss 204MB 或 voc_fv7 489MB），这里就能勾第二个了。
          {candidates.length ? <div style={{ marginTop: 4 }}>{candidates.map((c) => <label key={c.tag} style={{ display: 'inline-flex', alignItems: 'center', gap: 6, marginRight: 14 }}><input type="checkbox" checked disabled />{c.name}<span className="xm-sub" style={{ margin: 0 }}>还缺第二个</span></label>)}</div> : null}
        </div>
      ) : (
        <>
          <div className="xm-sub">两个以上模型各跑一遍，再把结果合成同一条人声 / 伴奏（只作用于主分离；拆主唱、去混响仍是单模型）。勾选要参加的模型：</div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: '6px 14px', margin: '8px 0' }}>
            {candidates.map((c) => (
              <label key={c.tag} style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 13, cursor: 'pointer' }}>
                <input type="checkbox" checked={sel.includes(c.tag)} onChange={() => toggle(c.tag)} />
                {c.name}
              </label>
            ))}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span className="xm-sub" style={{ margin: 0 }}>怎么合并（不是选模型）</span>
            <select className="xm-input" value={alg} onChange={(e) => setAlg(e.target.value)} title="合奏算法：把各模型的人声/伴奏合到一起的方式" aria-label="合奏合并方式">
              {ALGS.some((a) => a.value === alg) ? null : <option value={alg}>{alg}（当前设置）</option>}
              {ALGS.map((a) => <option key={a.value} value={a.value} title={a.value}>{a.label}</option>)}
            </select>
            <button className="xm-btn xm-btn-sm" onClick={save}>保存合奏设置</button>
            {active ? <button className="xm-btn xm-btn-sm" onClick={() => { setSel([]); void post('settings', { uvr6EnsembleModels: [] }).then((r) => { if (r.ok) { setNote('已关闭合奏，下一首学歌生效'); reload(); } else setNote(r.error ?? '没存上'); }); }}>关闭合奏</button> : null}
          </div>
          {savedAlg !== alg ? <div className="xm-sub" style={{ marginTop: 4 }}>还没保存：改完记得点「保存合奏设置」。</div> : null}
        </>
      )}
      {note ? <div className="xm-sub" style={{ marginTop: 6 }}>{note}</div> : null}
    </div>
  );
}
