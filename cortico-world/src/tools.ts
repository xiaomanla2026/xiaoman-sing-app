/** 工具声明；describe.json 与 tools() 都从这里取。 */
import type { ToolSpec } from 'cortico/core/types.ts';

export const XIAOMAN_TOOL_DECLS: readonly ToolSpec[] = [{
  name: 'xiaoman_sing',
  description: '点歌 / 唱歌 / 放原曲：让「小满的歌」桌面软件学一首歌并唱出来，或直接放原曲。用户说「唱 晴天」「点歌 晴天」「我想听你唱 晴天」「来一首 后来」「唱首歌 晴天」「翻唱 晴天」时调用（query 填歌名，可带歌手）；软件按它自己当前生效的配方/混音/音高/音色在后台学（3-10 分钟），学完把成品放到歌库并返回音频。**用户说「放歌 晴天」「放原曲 晴天」「听原版 晴天」时：调用本工具并设 original=true**（只放原曲、不学不搜：本地无损曲库优先，其次软件歌库里学过的原曲，返回音频）；没有原曲会提示你转告用户。搜到多个版本 / 本地有多首同名歌且没给 choice 时，工具只返回候选列表——先问用户要哪一首（编号或歌手/版本关键字），用户选定后再带 choice 调一次。同一首歌冷却期内再点，工具直接返回「《X》刚唱过，等会儿再点」——照实转告用户，别自己改时间。返回里带音频（成品 mp3，或原曲 flac/mp3；没有 ffmpeg 时可能是 flac）：**如果当前在 QQ 群/私聊里聊天，请立刻用 QQ 扩展的 qq_send 把这段音频发到当前会话**（成品用 voice=true 发语音/文件；原曲较长，建议 voice=false 当文件发）；如果没有 QQ 扩展或在本机对话，就不用额外发。',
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
      original: {
        type: 'boolean',
        description: '放原曲用：用户说「放歌 歌名」「放原曲 歌名」「听原版 歌名」时传 true——只放原曲，不学不搜（本地无损曲库优先，其次软件歌库里学过的原曲）；不传/false 就是点歌（学完唱出来）。',
      },
      hear: {
        type: 'boolean',
        description: '兼容参数：上游模型支持音频时能听到；无论是否填写，返回里都会附上成品音频供 qq_send 发送。',
      },
    },
    required: ['query'],
  },
}];
