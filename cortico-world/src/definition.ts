/** WorldDefinition：装配层按 `cortico.kind === 'world'` 认这个包。 */
import { join } from 'node:path';
import { describeTools, type WorldDefinition, type WorldDescribe } from 'cortico/world.ts';
import { XIAOMAN_DEFAULTS, XIAOMAN_ID, worldLabel, type XiaomanConfigSection } from './config.ts';
import { XIAOMAN_TOOL_DECLS } from './tools.ts';
import { XiaomanSingWorld } from './world.ts';

const DESCRIBE: WorldDescribe = {
  tools: describeTools(XIAOMAN_TOOL_DECLS, {
    xiaoman_sing: {
      zh: '点歌：让「小满的歌」桌面软件学一首歌并唱出来；学完在歌库里还能再听。',
      en: 'Ask the Xiaoman Sing app to learn and sing a song; it stays in the library afterwards.',
    },
  }),
  events: [],
};

export const XIAOMAN: WorldDefinition<XiaomanConfigSection> = {
  id: XIAOMAN_ID,
  label: worldLabel('zh'),
  defaults: () => structuredClone(XIAOMAN_DEFAULTS()),
  configOptions: () => [],
  create: (ctx) => {
    const dataDir = join(ctx.dataDir, XIAOMAN_ID);
    return new XiaomanSingWorld({ cfg: ctx.cfg, dataDir });
  },
  describe: DESCRIBE,
};
