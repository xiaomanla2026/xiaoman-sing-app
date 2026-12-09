/** 包入口：默认导出 `WorldDefinition`，加载器按 `cortico.kind === 'world'` 认它。 */
import { XIAOMAN } from './definition.ts';

export default XIAOMAN;
export { XIAOMAN };
export type { XiaomanConfigSection } from './config.ts';
