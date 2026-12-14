import { TrainCard } from './Studio';

/** 训练音色模型单独一页：歌库工具栏的 🎙 直接开这里，不用再进设置里找证书 */
export function TrainSheet({ onClose, embedded }: { onClose: () => void; embedded?: boolean }) {
  return (
    <div className={'xm-overlay' + (embedded ? ' is-embedded' : '')}>
      <div className="xm-scrim" title="点右上角 ✕ 关闭" onClick={onClose} />
      <div className="xm-drawer xm-studio">
        <div className="xm-drawer-head">
          <div className="xm-drawer-title">训练音色模型</div>
          <div className="xm-drawer-sub" style={{ margin: 0 }}>给她一段干净的干声，在这台电脑上训一个她自己的音色</div>
          <button className="xm-x" onClick={onClose}>✕</button>
        </div>
        <TrainCard />
      </div>
    </div>
  );
}
