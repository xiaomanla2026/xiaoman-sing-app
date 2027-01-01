import { TrainCard } from './Studio';

/** 训练音色模型（2026-12-18 新装）：页头 + 左主卡（步骤）/ 右参数卡（训练参数 + 开始训练） */
export function TrainSheet({ onClose, embedded, onOpenLearn }: { onClose: () => void; embedded?: boolean; onOpenLearn?: () => void }) {
  return (
    <div className={'xm-overlay' + (embedded ? ' is-embedded' : '')}>
      <div className="xm-scrim" title="点右上角 ✕ 关闭" onClick={onClose} />
      <div className="xm-drawer xm-studio">
        <div className="xm-page-head xm-learn-head">
          <div>
          <div className="xm-page-title">训练我的声音</div>
            <div className="xm-page-sub">用你自己唱的歌声，自动分离人声、拆主唱、去混响、切段，训出更像你的声音。</div>
          </div>
          <div className="xm-page-actions">
            <button className="xm-btn xm-btn-sm" onClick={onClose}>← 更多</button>
          </div>
        </div>
        <TrainCard onOpenLearn={onOpenLearn} />
      </div>
    </div>
  );
}
