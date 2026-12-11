# 发版凭据：各平台 token 在哪生成、怎么存

小满的各个发布渠道（GitHub / Gitee / Hugging Face / ModelScope）都需要一个访问令牌。
**只需生成一次**，之后存在本机文件里，小满直接用，不用每次再要。

令牌文件（本机，不进任何仓库/文档/聊天记录）：

```
C:\Users\Administrator\.dsh\xiaoman-credentials.json
```

字段：`gitee` / `huggingface` / `github` / `modelscope_cn` / `modelscope_ai`。
哪个是空的，就是那个平台还没存；填进去就复用。

---

## GitHub

1. 登录 https://github.com → 右上角头像 → **Settings**
2. 最下面 **Developer settings** → **Personal access tokens** → **Tokens (classic)**
3. **Generate new token (classic)**
4. 勾权限：`repo`（读写仓库、发 Release、传附件），要改 workflow 文件再加 `workflow`
5. 生成后复制 `ghp_...`，发给小满（或自己填进上面的 json）

> 用 Fine-grained token 也行：Repository access 选 `xiaomanla2026/xiaoman-sing-app`，权限给 Contents: Read and write、Releases: Read and write。

## Gitee

1. 登录 https://gitee.com → 右上角头像 → **设置**
2. 左侧 **私人令牌** → **生成新令牌**
3. 描述随便写（如 "xiaoman deploy"），权限勾 `repo`（或至少 `releases`）
4. 生成后复制，发给小满

## Hugging Face

1. 登录 https://huggingface.co → 头像 → **Settings**
2. **Access Tokens** → **New token**，类型选 **write**
3. 复制 `hf_...`，发给小满

## ModelScope

- 国内站 https://modelscope.cn → 个人中心 → **访问令牌** → 新建
- 国际站 https://modelscope.ai → 同上
- 复制后填 `modelscope_cn` / `modelscope_ai`

---

## 小满的用法

- 上传/改发布页时，小满先读本机这个 json，不再问你要
- 任何时候你都可以**撤销/轮换**某个平台的令牌（比如怀疑泄露），然后发新的，小满更新文件即可
- 这个文件在本机 `.dsh` 目录下，别把它同步到网盘或复制进仓库

## 安全提醒

- 令牌等于账号的写权限，**不要贴到公开聊天 / 截图 / 仓库里**
- 这次钓鱼站事件后你改了所有密码：如果哪个平台还挂着旧令牌，去该平台「已授权/活跃会话」里清一下
- 建议给 GitHub / Gitee 开 2FA
