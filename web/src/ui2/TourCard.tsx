/**
 * 2026-12-26：分步新手指引（3 步向导）。替换原来的一屏长文（旧的 TourCard 在 App.tsx 里留作 TourCardOld 备查）。
 * 触发：settings.tourSeen !== true（第一次打开）；「关于」页可再看一遍。
 */
import { useState } from 'react';

type Props = { onClose: (telemetry?: boolean) => void };

export function TourCard({ onClose }: Props) {
  const [step, setStep] = useState(0);
  const last = step === 2;
  return (
    <div className="xm-tour" role="dialog" aria-modal="true" aria-label="新手指引">
      <div className="xm-tour-card">
        <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 12 }}>
          <div>
            <div className="xm-tour-h">第一次用，跟我走三步</div>
            <div className="xm-tour-steps" aria-label={`第 ${step + 1} 步，共 3 步`}>
              {[0, 1, 2].map((i) => (
                <span key={i} className={'xm-tour-dot' + (i === step ? ' is-on' : '')}>{i + 1}</span>
              ))}
              <span className="xm-tour-stepn">第 {step + 1} / 3 步 · {['准备', '学歌', '听歌'][step]}</span>
            </div>
          </div>
          <button type="button" className="xm-x" aria-label="跳过引导" title="跳过引导" onClick={() => onClose()}>✕</button>
        </div>

        {step === 0 ? (
          <>
            <div className="xm-tour-sec">先把学歌环境装好</div>
            <p className="xm-tour-p">学歌前要先把「学歌环境」准备好（Python + PyTorch + 模型）。第一次会下几 GB，看网速，耐心等一会儿。</p>
            <ul className="xm-tour-list">
              <li>点底部 <b>「更多」→「设置」</b>（学歌配置）。</li>
              <li>在「一键准备」卡片上选链路：<b>推荐</b>（质量最好）/ <b>快速</b> / <b>轻量</b>；第一次先按 <b>推荐</b> 走。</li>
              <li>点 <b>「一键准备」</b>，等它装完；装好会自动回到主页，并提示「已经可以开始学歌了」。</li>
            </ul>
            <p className="xm-tour-p">这一步要联网，别中途关机。</p>
          </>
        ) : null}
        {step === 1 ? (
          <>
            <div className="xm-tour-sec">学第一首歌</div>
            <ul className="xm-tour-list">
              <li>点底部 <b>「学歌」</b>：贴 <b>B 站链接 / BV 号</b>，或者点「本地」选一个音频文件（flac 最好）。</li>
              <li>点 <b>「开始学」</b>，等它学完——<b>推荐</b>链路一首大约几分钟到十来分钟，看显卡。</li>
              <li>学歌时最好把别的 AI（生图、ComfyUI）和游戏先关掉，省得抢显存；<b>别中途重启</b>，断了在歌库点「重学」就行。</li>
            </ul>
          </>
        ) : null}
        {step === 2 ? (
          <>
            <div className="xm-tour-sec">听歌、修音、换声音</div>
            <ul className="xm-tour-list">
              <li><b>歌库</b>里点开就听，带歌词；想调哪里，播放页右上角有 <b>「修音」</b>（按句改，能撤销）。</li>
        <li><b>换声音 / 对唱</b>：在「设置」的音色与对唱设置里选。默认是小满（DDSP-SVC 6.3 · 3000 步）；更多音色（专业女声 opencpop-1500、男声 nansheng-tenor2、社区 DDSP-SVC 6.3 音色）在「模型 → 人声模型」里下载后选用；对唱默认只换女声轨，要男女声一起换，把「换声谁」改成「两个声部一起换」（也可以训练自己的声音来用）。</li>
              <li><b>训练自己的声音</b>：「更多」→「训练我的声音」。</li>
            </ul>
            <p className="xm-tour-p">更详细的说明（功能、常见问题、许可）在 <b>「更多」→「关于」→「打开详细说明书」</b>。</p>
            <div className="xm-tour-sec">帮小满数一下（可选，只发一次）</div>
            <p className="xm-tour-p">要不要给匿名安装计数加一？只发一个「+1」，不带机器码、路径、账号、版本，也不记 IP；不发完全没影响，以后也不会再问。本插件采用 <b>PolyForm Noncommercial 1.0.0</b>（非商业许可），详见「关于」页与说明书。</p>
            <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
              <button className="xm-tour-ok" style={{ flex: 1, marginTop: 0 }} onClick={() => onClose(true)}>好，发这一次</button>
              <button className="xm-tour-ok" style={{ flex: 1, marginTop: 0, background: 'transparent', color: 'inherit' }} onClick={() => onClose(false)}>不用了</button>
            </div>
            <button className="xm-tour-ok" style={{ marginTop: 8, background: 'transparent', color: 'inherit' }} onClick={() => onClose()}>先不管，开始用</button>
            <div className="xm-tour-foot">这些只在第一次出现，不再打扰；以后想再看，到「更多 → 关于 → 再看一遍新手指引」。</div>
          </>
        ) : null}

        <div className="xm-tour-nav">
          {step > 0 ? <button className="xm-tour-btn" onClick={() => setStep(step - 1)}>上一步</button> : <span />}
          {!last ? <button className="xm-tour-btn is-primary" onClick={() => setStep(step + 1)}>下一步</button> : <span />}
        </div>
      </div>
    </div>
  );
}
