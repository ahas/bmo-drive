[English](README.md) | [한국어](README.ko.md) | [日本語](README.ja.md) | **简体中文**

# bmo-drive

一个拥有独立 API 的单一服务形式的文件查看器。本机的磁盘、Garage 以及各节点的卷由账户服务的关系答复可以到达的人当作“位置”来浏览；
每个所有者都有一个带配额的、只属于自己的 BMO 网盘，可以读取和修改其中的内容；共享链接可以把一个文件或文件夹交给
没有令牌的人；成员共享则让读者所在公司的成员也能读取它。除服务之外，二进制文件还包含命令 `bmo-drive file share`、
客户端以及 harness 插件（MCP 服务器 `bmo-drive mcp` 和 `bmo-drive-mcp` 技能）。它的托管工具 `drive`
把某人自己的文件交给那个人的主管去读取：那人能够到达的位置、一个文件夹的条目，以及一个文件；小的文本文件以其
文字作答，否则把该文件写下到本机上的一个路径；还可以建立文件夹、把本机的文件写入网盘、移动与复制条目、不可挽回地删除条目，以及用链接把条目交给别人，其中删除与分享只在本人用自己的话提出要求时才做。每一个条目都只为这样一个人办事：它所答复的那一轮发言全部出于此人
自己；条目不把某个人、某个账户或某个所有者键作为参数，因此并非出自这一个人的那一轮发言在任何读取之前就被拒绝。
本机的路径只在该人自己的范围内开放。谁能到达什么，只按账户服务在账户、组织与网盘所存之物之间指定的关系来判断，服务内部不另设权限规则。其他所有单元都通过各自的 API 访问，详见 `docs/api.md`。

## 测试

服务的测试位于 `tests/`，用 `cargo test` 运行；只运行托管工具的测试时用 `cargo test --test main tool::`。前端包的
浏览器测试和语言包测试位于 `client/tests/`，在 `client/` 中用 `bun run check` 运行。个人数据规则
（`PERSONAL-DATA.md`）由测试平台的 `personal-data` 检查负责执行。

## 目录结构

| 文件夹 | 内容 |
|---|---|
| `src/` | 服务、命令、客户端、托管工具和 MCP 服务器，由一个 crate 拆分成各自的模块 |
| `examples/` | `tool_schemas`，把托管工具的模式写入其文件夹 |
| `migrations/` | 存储：按顺序创建各张表的语句 |
| `plugin/` | harness 插件的技能，`skills/bmo-drive-mcp/` |
| `skills/` | 本服务的技能，在首次调用其托管工具时交给会话 |
| `tools/` | 托管工具 `drive/`：其清单、每个条目所定的模式，以及共用的说明书 |
| `client/` | 控制台插件包：Files 页面和文件共享页面，是一个独立项目，构建配置位于 `client/console/` |
| `deploy/` | 服务的用户单元 |
| `docs/` | 服务行为的规范说明以及 OpenAPI 文档 |
| `scripts/` | 与声明一并生成的、把本应用从机器上移除的脚本 |
| `tests/` | 目前已有的行为测试 |

根目录下有 Cargo 清单、`bmo-app.toml`(唯一声明;`testbed.toml`、`install.toml`、`deploy/` 单元与 `scripts/remove.sh` 由它生成)、`rustfmt.toml`、`CLAUDE.md`、`PERSONAL-DATA.md`、
`korean-ledger.json`、`settings.toml`、`settings.local.toml.example`（部署时提供的本地设置示例）以及 `LICENSE`。

## 控制台插件包

`client/` 中是构建在 bmo-ui 之上的 Files 页面和文件共享页面。它是遵循 bmo-ui 控制台插件契约（bmo-ui 的
`docs/console-bundles.md`）的前端包，本服务在其中做出的选择见 `docs/api.md` 的「The console face」。它的文案放在
自己的语言包 `client/i18n/` 中，每个语言区域一个文件，位于 `drive.*` 下，并为 `docs/api.md` 中的每个拒绝代码提供
`drive.error.<code>`。

- **构建。** `bun run bundle` 借助 bmo-ui 的前端包构建，从页面源码生成 `client/dist/`。该构建不会打包控制台共享的
  库，并写出前端包所依赖的层：模块 `bundle.js`（其默认导出包含两个页面的路由）、样式表 `bundle.css`（页面在层的
  设计令牌上使用的工具类）、`words.json`（以语言区域为键的单个对象形式的语言包）以及 `layer.json`。页面未经导入就
  使用的组件和 Vue、Nuxt 函数会在构建时导入，构建配置位于 `client/console/`。每次发布时部署都会构建该文件夹，服务
  则连同清单一起提供这些文件。
- **层。** `client/vendor/` 中是 bmo-ui 发布命令原样写出的 bmo-ui 发布文件，也就是 bmo-chat 的
  `shared-versions.toml` 所固定的那一个；前端包针对它进行安装、构建和类型检查。组件库固定在该发布版本指定的确切
  版本，安装时会应用层自身的补丁（包括其基础组件和图标），补丁位于 `client/patches/`，每个补丁只适用于它所指定的
  确切版本。`client/` 中的 Nuxt 配置仅用于类型检查。
- **类型。** 页面对服务响应的类型由 `bun run api` 从 `docs/openapi.json` 生成到 `client/shared/openapi.ts`。

## 文档

| 文档 | 内容 |
|---|---|
| `docs/files.md` | 文件查看器：机器、位置、围栏、读取、修改、受保护位置、共享链接和成员共享 |
| `docs/api.md` | 路由、响应与拒绝、事件、命令、harness 插件、客户端、对其他单元的调用以及设置 |
| `docs/openapi.json` | 同一契约的机器可读形式，由 `bmo-drive openapi` 生成 |
| `PERSONAL-DATA.md` | 本仓库中绝不能出现的内容（人的姓名、地址、路径、设备或网络信息、聊天室成员或公司的信息、真实对话中的任何一行），以及执行这一规则的检查 |

## 版本

版本属于整个套件，在构建时从 git 标签读取；crate 的版本只是永不变动的占位值（见 `docs/api.md` 的「Versions」）。

## 许可证

MIT。全文见 `LICENSE`。
