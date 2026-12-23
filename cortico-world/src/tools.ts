/** 工具声明；describe.json 与 tools() 都从这里取。 */
import type { ToolSpec } from 'cortico/core/types.ts';

export const XIAOMAN_TOOL_DECLS: readonly ToolSpec[] = [{
  name: 'xiaoman_sing',
  description: '点歌：让「小满的歌」桌面软件（0.4.3）学一首歌并唱出来。用户说「唱 晴天」「来一首 后来」时调用。本地曲库有多首同名歌且没给 choice 时，工具会只返回候选列表——先问用户要哪一首，用户选定后再带 choice 调用。软件按它自己当前生效的配方/混音/音高/音色在后台学（3-10 分钟），学完把成品放到歌库。返回里带成品音频（mp3；没有 ffmpeg 时为 flac）：**如果当前在 QQ 群/私聊里聊天，请立刻用 QQ 扩展的 qq_send（voice=true）把这段音频发到当前会话**；如果没有 QQ 扩展或在本机对话，就不用额外发。',
  tags: ['speak'],
  parameters: {
    type: 'object',
    additionalProperties: false,
    properties: {
      query: {
        type: 'string',
        maxLength: 100,
        description: '歌名，可以带歌手（如「晴天 周杰伦」）。',
      },
      choice: {
        type: 'string',
        maxLength: 60,
        description: '本地曲库有多首同名歌时用：候选的编号（如「2」）或歌手/文件名关键字（如「张靓颖」）。先问过用户要哪一首、用户选定后再填。',
      },
      hear: {
        type: 'boolean',
        description: '兼容参数：上游模型支持音频时能听到；无论是否填写，返回里都会附上成品音频供 qq_send 发送。',
      },
    },
    required: ['query'],
  },
}];
