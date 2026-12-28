/** 配置：只暴露「服务地址」和「发送方式」，最简。 */
import type { Language } from 'cortico/core/language.ts';
import type { ConfigGroup } from 'cortico/core/types.ts';

export const XIAOMAN_ID = 'xiaoman-sing';

/** config.json 的 `worlds.xiaoman-sing` 段。 */
export interface XiaomanConfigSection {
  enabled: boolean;
  /** 小满的歌软件地址。 */
  serverUrl: string;
  /** 学一首最多等多少分钟。 */
  maxWaitMinutes: number;
  /** 本地无损曲库目录（可选，逗号分隔，如 F:/张靓颖,F:/YINYUE）；留空 = 不找本地无损库，新歌直接搜 B 站 */
  localDirs: string;
}

export const XIAOMAN_DEFAULTS = (): XiaomanConfigSection => ({
  enabled: true,
  serverUrl: 'http://127.0.0.1:17890',
  maxWaitMinutes: 15,
  localDirs: '',
});

export function worldLabel(language: Language): string {
  return language === 'zh' ? '小满的歌' : 'Xiaoman Sing';
}

/**
 * 2026-12-24：给 Coopanion 0.2.28 的配置面用的配置组（新形状：schema.properties 的键是 cfg 里的点分路径）。
 * world.ts 的 webUi().config 返回它 → 页面出现「配置」页签，面板里 ctx.setConfig('world:xiaoman-sing', {...}) 也能写回 config.json。
 */
export function worldConfigGroup(language: Language): ConfigGroup {
  const zh = !language || String(language).toLowerCase().startsWith('zh');
  const key = (name: string) => `worlds.${XIAOMAN_ID}.${name}`;
  return {
    id: `world:${XIAOMAN_ID}`,
    owner: `world:${XIAOMAN_ID}`,
    schema: {
      type: 'object',
      title: zh ? '小满的歌' : 'Xiaoman Sing',
      description: zh ? '小满的歌软件地址、学一首最多等多久' : 'Xiaoman Sing app address and max wait time',
      properties: {
        [key('serverUrl')]: {
          type: 'string',
          title: zh ? '小满的歌软件地址' : 'App URL',
          description: zh ? '默认 http://127.0.0.1:17890（软件装好打开就是）' : 'Default http://127.0.0.1:17890',
        },
        [key('maxWaitMinutes')]: {
          type: 'number',
          title: zh ? '学一首最多等多久（分钟）' : 'Max wait (minutes)',
          description: zh ? '默认 15 分钟；超时先回一句「还在学」' : 'Default 15',
          minimum: 1,
          maximum: 60,
        },
        [key('localDirs')]: {
          type: 'string',
          title: zh ? '本地无损曲库目录（可选）' : 'Local lossless folders (optional)',
          description: zh ? '逗号分隔，如 F:/张靓颖,F:/YINYUE；留空 = 不找本地无损库（新歌直接搜 B 站）' : 'Comma separated folders; leave empty to skip',
        },
      },
    },
  };
}

/** 配置组（旧形状，保留不动；目前 world.ts 用的是上面的 worldConfigGroup）。 */
export function configGroups(language: Language): ConfigGroup[] {
  const zh = language === 'zh';
  return [
    {
      id: 'service',
      title: zh ? '服务' : 'Service',
      items: [
        {
          key: 'serverUrl',
          kind: 'text',
          title: zh ? '小满的歌软件地址' : 'App URL',
          hint: zh ? '默认 http://127.0.0.1:17890（软件装好打开就是）' : 'Default http://127.0.0.1:17890',
          default: 'http://127.0.0.1:17890',
        },
        {
          key: 'maxWaitMinutes',
          kind: 'number',
          title: zh ? '学一首最多等多久（分钟）' : 'Max wait (minutes)',
          hint: zh ? '默认 15 分钟；超时先回一句「还在学」' : 'Default 15',
          default: 15,
          min: 1,
          max: 60,
        },
      ],
    },
  ];
}
