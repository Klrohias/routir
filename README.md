# Routir

Routir 是一个以项目为中心的 AI API 网关：每个项目可以绑定一个渠道并创建多个 API Key，渠道负责按优先级和权重选择上游，系统记录实时请求、估算 token、单价和最终费用。

## 技术栈

- **后端**：Rust、Axum、Tokio、SeaORM Migration、PostgreSQL
- **前端**：Vite、Vue 3、TypeScript、Vue Router、Pinia、Axios
- **协议**：OpenAI Chat Completions、OpenAI Responses、Responses WebSocket、Anthropic Messages、Gemini GenerateContent、Images Generations / Edits、Embeddings、Rerank

## 本地启动

### 1. PostgreSQL

使用 PostgreSQL 13+。已有本机 PostgreSQL 时，创建 `routir` 数据库和用户后复制配置（已有 `backend/.env` 时直接修改，不要覆盖）：

```sh
cp -n .env.example backend/.env
# 修改 DATABASE_URL
```

没有数据库时：

```sh
docker compose up -d postgres
cp -n .env.example backend/.env
```

### 2. 构建和运行

后端只需要 Rust，不依赖 Node.js。启动时通过 SeaORM Migration 初始化 PostgreSQL 并自动执行尚未应用的迁移。第一次注册的用户自动成为管理员，务必在对外开放之前完成首次注册。

管理员在「系统设置 → 注册协议」分别启用服务条款和隐私政策，选择 HTTP(S) 链接或 Markdown 正文。两项默认关闭，关闭时保留草稿。注册页在新标签页打开文件，勾选同意后提交 `/api/settings` 的 `agreement_version` 作为 `accepted_version`。后端校验并记录版本和时间。外链版本按 URL 而非远端正文计算，更新外部文件时请使用新的版本化 URL。

```sh
cd backend
cargo run --locked
```

Debug 和 Release 都会把 `backend/console-dist/` 的内容编译进二进制文件，不会执行前端构建，也不会在运行时读取该目录。仓库中默认只有 `.gitkeep`，此时 `/` 返回 404，`/health`、`/api` 和 `/v1` 下的接口正常工作。

如需一体化发布，在仓库根目录执行以下命令（需要 Node.js 22.12+ 和 pnpm）。确保 `console-dist/` 中没有需要保留的旧产物或敏感文件。

```sh
cd frontend
pnpm install --frozen-lockfile
pnpm build
cp -R dist/. ../backend/console-dist/
cd ../backend
cargo clean -p routir --release
cargo build --release --locked
./target/release/routir
```

打开 `http://127.0.0.1:3000`。也可自行准备 `console-dist/`，无需额外编译开关。增加或删除文件后，先用 `cargo clean -p routir`（Release 加 `--release`）确保宏重新扫描目录，再编译。

只需分发 `target/release/routir`，运行时只读取 `DATABASE_URL`（必填）和 `BIND_ADDR`（默认 `127.0.0.1:3000`），进程环境优先于工作目录中的 `.env`。部署时需持久化工作目录中的 `.routir-key`，迁移部署请保留原密钥。在反向代理后运行时，将整个站点转发到 Routir，启用 WebSocket Upgrade、关闭 SSE 代理缓冲并延长读取超时。

#### Docker 一体化构建

推送匹配 `v*` 的 Git 标签（如 `v1.2.3`）时，GitHub Actions 自动构建镜像并发布到 `ghcr.io/<owner>/<repo>:v1.2.3`，同时更新 `:latest`。预发布标签也会更新 `:latest`。工作流使用仓库自带的 `GITHUB_TOKEN`，需要写入 GHCR 包的权限。

从仓库根目录构建。前端构建、Rust 编译和最终运行镜像均基于 Alpine。Dockerfile 先构建 Vue 控制台，将产物复制到构建阶段的 `backend/console-dist/`，再用 musl 工具链编译 Rust，不使用宿主机的前端产物。Rust 第三方依赖通过独立 Docker 层预编译，修改业务源码或前端资源时可复用。运行前在当前终端设置容器可访问的 `DATABASE_URL`，注意容器内的 `127.0.0.1` 不指向宿主机。

```sh
docker build -t routir:local .
docker run --rm -p 127.0.0.1:3000:3000 -e DATABASE_URL \
  -v routir-data:/data routir:local
```

容器默认监听 `0.0.0.0:3000`，以 UID 10001 运行。请保留 `/data` 卷及其中的 `.routir-key`，并与数据库一起备份。

### 3. 前端热更新（可选）

```sh
cd frontend
pnpm install --frozen-lockfile
pnpm dev
```

访问 `http://127.0.0.1:5173`。Vite 开发服务器会把 `/api`、`/v1` 和 WebSocket 请求代理到后端。两个端口不共享浏览器登录状态。热更新不修改 `console-dist/`。

### 4. 首次配置

管理员可在「系统设置」中修改站点名称、站点 URL、Logo 图片 URL 和登录页介绍。站点 URL 为公开的 HTTP(S) 源地址，不带子路径，留空时按当前域名生成 API 地址；它不改变监听地址或请求代理。Logo 需使用可公开访问的图片地址，留空使用默认图标。品牌设置保存后无需重编译。

登录后进入项目列表。点击项目进入 `/projects/:id/overview`，侧栏切换为该项目的概览、密钥、实时观测和用量统计，点击「返回项目列表」恢复全局导航。上游新增、编辑分别使用 `/upstreams/new` 和 `/upstreams/:id`。

1. 新建渠道，设置计费倍率。在上游管理中选择渠道、协议，填写 API 地址、密钥、对外模型列表。地址可以包含 `/v1`。支持从上游 `GET /v1/models` 拉取并选择性加入模型列表。映射单独指定对外模型名对应的上游模型。
2. 在「模型定价」手动设置，或在「定价同步」选择 `models.dev`（依次匹配 OpenAI、Anthropic、Google）或 [New API · BaseLLM](https://basellm.github.io/llm-metadata/api/newapi/ratio_config-v1-base.json)（原始分档表达式）。按对外模型名精确匹配，预览差异后勾选应用，保留手动价格和工具单价。可在「最近同步」撤销所选批次。映射的别名要按对外名称设置价格，未定价的模型拒绝调用。
3. 为付费调用生成兑换码，在余额与充值页面兑换。账户余额在所有项目间共享。
4. 创建项目并绑定渠道，在 API 密钥页创建并保存一次性显示的完整密钥。每次请求先匹配模型和协议，再在最高优先级内按权重随机选择上游。
5. 只有配置 SMTP 并开启注册邮箱验证后，用户才能在「个人设置 → 邮箱 → 修改」中用当前密码和新邮箱验证码自助换绑。仅开启密码找回不满足条件。其他情况请联系管理员。
6. 管理员可在「用户管理」直接修改自己和其他用户的邮箱、用户名、密码和总余额。不能停用、降级或删除自己。修改本人时保留当前会话，修改他人后对方需重新登录。余额不得低于冻结额，调整差额计入账户流水。有非零余额、项目、调账、兑换或调用记录的账户不可直接删除，可改为停用。
7. 兑换码可逐个删除或跨页清理所有已使用的兑换码。删除会销毁凭证，不冲销历史充值。CSV 导出范围是所有符合筛选条件的记录。

## 前端结构

`frontend/src/` 根目录只保留应用入口 `main.ts` 和根组件 `App.vue`。

- `router/` 管理路由、登录守卫和导航项。`navigation.ts` 中的菜单分组同时决定工作空间及项目页面的路径匹配。
- `layouts/` 放控制台外框、导航和项目切换器。`views/` 放页面，按 `account/`、`projects/` 和 `admin/` 分组。
- `components/` 放通用及业务组件。`composables/` 放页面状态、数据加载和轮询等组合式逻辑。
- `api/client.ts` 配置 Axios 和鉴权拦截器。`stores/workspace.ts` 管理 Pinia 工作空间状态。
- `types/` 放共享类型，`utils/` 放格式化、监控和实验室工具，`assets/styles/` 放全局样式。原样发布的静态文件放在 `frontend/public/`。

## 后端结构

- `backend/src/main.rs` 读取启动参数并启动服务，`app.rs` 初始化数据库、迁移、加密和 HTTP 客户端。
- `entities/` 定义请求和查询数据结构，`routes/` 按业务注册 Axum 路由并处理 HTTP 参数和响应。
- `services/` 实现业务逻辑和后台任务。`services/gateway/` 分开处理请求路由、HTTP、WebSocket、图片表单、用量解析和结算。
- `db.rs` 和 `error.rs` 提供公共查询与错误处理，`web.rs` 负责嵌入资源与 SPA 回退。数据库基线位于 `backend/migration/`。

## 在线配置

管理员可以在「系统设置」编辑品牌、注册策略、邮件服务、验证码有效期和运行日志级别。配置保存在 PostgreSQL 中。邮件发送时读取最新配置，日志级别即时作用于当前实例并在重启后恢复。

- 支持隐式 TLS（默认 465）、强制 STARTTLS（默认 587）和仅限本机回环地址的无认证中继。端口可修改。发件人可填邮箱，或填写 `Routir <mailer@example.com>`。
- 「测试连接」使用表单参数建立连接并按配置认证，不会发送邮件或保存设置。保存时校验字段，不保证真实邮件能投递。验证邮件是否到达需用收件邮箱测试。
- 密码或授权码加密保存，管理接口只返回有无密码。留空沿用原密码，更换主机、端口、连接方式或账号后必须重新输入。关闭 SMTP 并保存会清除配置，需同时关闭邮箱验证和密码找回。

### 控制台接口约定

- `PUT /api/settings` 整体保存站点和运行配置。提交完整的站点字段、注册和验证策略、`runtime.log_level` 与 `runtime.smtp`。明确传入 `runtime.smtp: null` 才会清除 SMTP。只读字段 `smtp_ready` 由服务端计算。
- `GET /api/projects/{project}/models?key={key_id}` 使用该项目内的密钥 ID 过滤实验室可用模型。跨渠道浏览可使用 `GET /api/catalog`。外部客户端继续通过 Bearer 密钥访问 `GET /v1/models`。
- `POST /api/prices` 保存表达式时只提交模型名和表达式。基础单价需同时提供输入、输出价格，支持显式的零价。

## 模型监控

「上游管理 → 测活」可对指定上游的已保存模型发起一次真实请求，包括尚未启用的上游。选定协议后可编辑请求 JSON，服务端自动应用模型映射和密钥。手动测活限时 30 秒，可能产生供应商费用，不扣用户余额、不修改定时监控配置，也不计入可用率。

在「模型目录」选择渠道、协议和监控来源，点击模型名查看分小时的状态、性能趋势、渠道对比及试算。每 30 秒刷新最近 24 小时，按请求数计算成功率。≥ 99% 正常，≥ 90% 且低于 99% 波动，其余为异常。无样本单列，少量样本需结合样本数和最近时间判断。模型能力由管理员在上游模型的协议设置中标注，目录只展示同渠道所有启用上游对该模型共同标注的能力。

- 被动监控记录请求渠道、计费模型和协议，区分 Responses HTTP 与 WebSocket。未转发、用户中断、过期回收及 HTTP 400/413/415/422 不计入。completed 为成功，error 和 incomplete 计为失败。
- 首字只统计有流式事件的成功样本。输出速度按实报正数输出 tokens 除以对应请求的端到端总秒数计算。全部来源按样本合并，可单独筛选真实请求和主动探测。上游明细仅管理员可见。
- 「平台管理 → 模型监控」的主动探测默认关闭。选择上游、对外模型和协议，编辑 JSON，设置间隔与超时并保存。默认间隔 300 秒、超时 20 秒。目标绑定渠道，失效时暂停。支持 HTTP JSON、SSE 和 responses.ws，图片编辑探测使用 JSON 图片地址。每个目标的测试请求不含 model，自动应用上游映射和认证。不要在请求中保存敏感信息。
- 主动探测会产生真实供应商用量，不经用户账本。每个进程最多同时执行 4 个任务，数据库原子领取任务，结果保留约 48 小时。立即停止调度不会撤销已发请求。监控不改变生产路由和权重。

## 计价表达式

在「模型定价」选择「设置价格」或编辑已有模型。每个模型选择基础单价或计价表达式，计算费用后统一乘渠道倍率。手动价格不会被定价同步覆盖。模型目录会展示公式，请勿写入秘密信息。

纯 Rust 实现 [New API 计价表达式](https://docs.newapi.pro/zh/docs/guide/feature-guide/admin/billing-expression) 的常用子集，无需 Go。下面示例按完整输入长度选档，命中缓存的部分单独计价。

```text
len <= 128000
  ? tier("standard", p * 2 + c * 8 + cr * 0.2)
  : tier("long", p * 4 + c * 16 + cr * 0.4)
```

- 每个分支用 `tier("档位", 费用)`。Token 系数单位为美元 / 百万 tokens。按次使用 `tier("request", fixed(0.01))`。按张可用 Routir 扩展 `tier("image", fixed(0.04)) * image_count`，预冻结按请求张数，结算按返回张数。
- `p` 和 `c` 是输入及输出，自动排除表达式单列的缓存读取 cr、写入 cc / cc1h / cc12h、图片 img / img_o、缓存图片 img_cr、音频 ai / ao。len 始终是完整输入。细分用量依赖上游 usage，缺失的细项按 0 处理。
- 支持算术、比较、逻辑、三元条件、min / max / abs / ceil / floor、has、header、param 和 hour / minute / weekday / month / day。时区名如 Asia/Shanghai，周日为 0。请求开始时固定计价时间。可在公式外乘 `(param("service_tier") == "priority" ? 2 : 1)`。客户端可以控制业务头及请求字段，避免将它们用作折扣授权依据。
- param 支持点路径、数组下标和数组长度 #，未实现完整 GJSON 查询和通用 Expr 脚本。表达式最多 4096 字节、256 个词元，嵌套深度受限。管理员可在页面试算或 POST `/api/prices/preview`，请求示例为 `{"expression":"tier(\"base\", p * 2)","tokens":{"p":1000},"context":{"body":{},"headers":{}}}`。
- 预冻结和结算共用请求开始时的规则及渠道倍率。流水可查看公式、命中档位和最终费用。试算结果不含渠道倍率。预冻结计算失败时拒绝请求，结算计算异常时记录错误并释放冻结，不回退到基础单价。

## 计费与限制

### 价格版本与附加规则

- 「模型定价 → 历史版本」可查看和恢复快照。回滚产生新手动版本，不改变历史及在途请求。`GET /api/prices/sync` 只预览，`POST /api/prices/sync` 提交预览返回的 `fingerprint`，差异变化时拒绝应用。「最近同步」可撤销批次；首次定价的模型恢复为未定价。若批内模型后来又修改或归档，整批撤销被拒绝。
- 基础价 `extras.write`、`write_1h` 为普通、1 小时缓存写入美元 / 百万 tokens，未配置时依次回退到普通写入和输入单价。Anthropic 的输入总量包含独立上报的缓存读取、写入；表达式 `cc` 不重复包含 `cc1h`。
- `extras.images` 按请求的 `size:quality` 配置美元 / 张，如 `1024x1024:high`。默认参数为 `auto`，优先级为精确匹配、`size:*`、`*:quality`、固定张价、Token 计费。支持 JSON 和 multipart 图片请求。
- `extras.tools` 按工具名设置美元 / 千次，例如 `{"web_search":10,"get_weather":2.5}`。自定义函数按上游返回的名称精确匹配，区分大小写。模型未设置时继承全局价，两处均未设置则免费。预冻结按声明的工具预估，结算按上游返回的调用记录或计数计算，不重复累计流式事件和最终汇总。工具费叠加于基础价或表达式，乘渠道倍率，不乘 Token 阶梯。函数按模型发出的调用计次，不代表客户端实际执行成功。未返回可识别调用信息时不收工具费。Google 搜索按 `webSearchQueries` 条数或每次含查询的请求二选一。采购成本仍按原采购规则统计，不自动计入供应商工具附加费。

- 每次请求先在 PostgreSQL 中锁定所有者账户，检查可用余额、项目 UTC 月预算、密钥累计上限。默认预算和密钥上限均为空，代表不限。可用余额为账户余额减去所有未结算冻结额。项目月度按发起时间归属，预算和限额包含历史用量。
- 预冻结使用估算输入和请求指定的最大输出量。未设置输出上限时对话默认按 1024 tokens，图像默认按每张 4096 tokens，向量和重排按 0 输出。管理员可在线修改默认值和输出安全系数。按张计费直接按 n 冻结。冻结额不能保证覆盖所有上游实际成本。
- 请求开始时快照单价、渠道倍率和阶梯规则。阶梯按实际输入 tokens（含缓存）匹配已达到的最高起点，整单 Token 费用乘以该档倍率。普通输入、缓存命中、图片输入、输出分别乘以每百万单价，再乘渠道和阶梯倍率，除以一百万。未指定缓存或图片输入价时沿用输入价。若缓存和图片统计重叠，优先计缓存，剩余图片 tokens 不超过未命中输入。按张价格不叠加阶梯。
- OpenAI 的 cached_tokens 从 prompt_tokens_details 或 input_tokens_details 获取。未改名时保留原始请求体，映射时仅改写顶层 model。业务请求头默认转发，过滤凭证、Cookie、来源和连接相关头，使用上游密钥。流式 Chat 客户端建议指定 `stream_options.include_usage=true`，实验室会自动设置。缺少用量时按文本字节估算，标记为 ≈。
- 成功后按实际费用结算，差额释放。失败不扣款，断流按可观察用量处理。实际费用高于可扣额度时，仅扣至可用上限，差额记为 shortfall，平台自行承担。每 2 分钟更新活跃请求心跳，每分钟扫描超过 15 分钟无心跳的冻结，超时释放并标记 expired，不自动追扣上游损失。
- 账户流水汇总自己承担的调用、余额调整和兑换充值。项目流水对该项目的成员可见。通过鉴权后被网关拒绝的请求记录为 rejected。未通过身份认证或在请求体大小检查阶段被拦截的流量不会写入项目流水。成功转发的 HTTP 响应会带 X-Routir-Request-Id。
- WebSocket 每条连接固定一个上游，支持顺序多轮。每轮独立检查密钥权限和冻结预算。
- 公网运营前请设置网关策略和报警阈值，并按实际请求规模评估 PostgreSQL 限流与历史流水聚合的成本。

## 管理控制台

管理员从工作空间进入「管理控制台」。所有新增策略保存在 PostgreSQL 中，无需修改环境变量或重启。初始不限流、不熔断、不重试、不推送告警。财务记账、权限校验和管理操作审计始终开启。

### 升级与账务

- `m20261220_000008_pricing` 将已有定价记为初始版本，并替换冻结和结算函数。先备份数据库、主密钥并排空旧实例。价格回滚不等同于数据库降级。
- 运营仪表盘展示请求量、Token、净消费、异常与拒绝的趋势及峰值。24 小时、7 天、30 天分别按 5 分钟、1 小时、6 小时聚合，空区间补零。

- 升级前备份数据库和 `.routir-key`，避免新旧实例同时运行。`m20261218_000004_operations` 会锁定相关表，按账户当前余额生成期初事件，对未完成调用补录冻结，不重复扣除历史消费。迁移前的旧明细仍可在费用流水查看。为保护财务历史不提供自动降级，回退前需处理迁移后的新增交易。
- 「我的账户 → 资金明细」记录充值、调整、冻结、释放、实扣和退款。每项有唯一 ID、来源编号、余额和冻结额快照；释放与实扣同事务提交。避免通过 SQL 直接改余额，这会产生对账差异。
- 「全站资金流水」和「全站请求」可用请求 ID 互查。「资金对账」按需从期初及资金事件重算，检查账户余额、未结算冻结额，不自动改账。全站请求的「待核查」包含少扣、估算完成、断流和超时释放。管理员可填写处理结论，或向付款账户退款（每请求至多一次，允许部分退款，不超过实扣）。退款不重置历史调用量和密钥、项目已用预算。
- 「采购成本」按上游与映射前的计费模型设置输入、缓存、图片输入、输出及可选按张采购价。每次调用在分配上游时保存快照，调价和清除不追溯。仪表盘按请求发起日期聚合净消费与成本，已知毛利润只统计有采购成本的请求，不替代供应商账单。
- 「操作审计」记录管理员对平台管理 API 的写操作，包括操作者、路径、白名单中的操作参数、时间及结果。不会保存完整请求体、登录口令、上游密钥或 SMTP 凭证。没有 HTTP 结果表示未确认，不等于失败。

### 网关策略与告警

- 流量限制可按用户、项目、密钥、上游配置通用和单对象策略，取最严格的适用限制。RPM、TPM 按滚动 60 秒计算；在途使用预估 Token，结束后使用结算 Token。并发按未结算请求计算，含 SSE、实验室、WebSocket 每轮生成，不包括空闲连接和模型列表。超限返回 429；上游无容量时先尝试其他候选。
- 密钥按 UTC 自然日限制支出。管理员限额填 0 表示不设限制；项目所有者在密钥管理中留空表示不限，填 0 则禁止正费用调用。轮换立即使旧凭证失效，保留 ID、历史用量和全部策略，新值仅显示一次。
- IP 白名单支持 IPv4、IPv6、CIDR。管理员和所有者白名单同时生效。默认只看直连 IP；使用反向代理时仅将实际直连的可信代理地址加入「反向代理」，并确保代理用真实来源覆盖 `X-Real-IP`。未收到有效来源时受限密钥拒绝访问，不要信任任意客户端转发头。
- 熔断按上游和模型独立统计。主动探测、实际调用可触发熔断和恢复；冷却后放行单次试探。全部熔断时返回 503。自动切换仅针对 HTTP 建连失败，排除已尝试的上游，共享原请求 ID 和冻结记录，不重放 HTTP 错误响应、已发送的流或 WebSocket 消息。修改失败次数阈值会重置熔断状态。
- 低余额和月预算告警发给账户所有者，月预算含在途冻结。上游异常发给管理员。可配置同类通知冷却时间、站内通知和邮件同步投递。邮件须先配置 SMTP，投递失败每 5 分钟重试，最多尝试 3 次。关闭邮件通知会取消待发送任务，不删除站内通知。
- 归档渠道前先迁移项目和上游；归档上游会移除定时探测目标。恢复渠道或上游后需手动启用。归档销售价会暂停该模型计费路由，自动同步跳过该价格。永久删除必须先归档，保留历史账单所需的关联记录，清除已删除上游的凭证。

## 项目协作

「分账与月账单」按 UTC 请求发起月份，按成员、密钥和计费模型归集。实验室归调用人，外部调用归密钥创建者，共享密钥不能识别具体持有人。可筛选成员并导出 CSV。退款冲减原月，冻结单列；历史账单动态重算，不是锁定的发票。分账只作成本归属，不从成员余额代扣。接口 `GET /api/projects/{project}/months/YYYY-MM`。

项目所有者可在「设置」编辑名称、描述和渠道，按用户名管理成员，设置预算和模型别名，并管理全部密钥。只读成员可查看项目用量、密钥前缀和费用流水。开发者还可在实验室使用项目密钥，并创建和管理自己创建的密钥。所有密钥共用项目月预算，费用由所有者承担。单把密钥的策略只作用于该密钥，不是成员级额度。已有密钥明文不可回查。

开发者被降级或移除后，其创建的密钥自动停用，恢复角色不会自动启用。其他成员创建的凭据不受影响，如曾共享请另行轮换。升级前的密钥归原项目所有者创建，轮换不会修改创建者。

「设置 → 危险操作」可暂停项目的新请求，不改变各密钥原有开关。删除项目会永久撤销密钥、移除成员和别名并释放项目名称；历史账户流水和在途请求的结算仍保留。

项目所有者在「API 密钥 → 管理」可修改名称、启用状态、累计限额、到期时间、模型和协议白名单。其他成员只能查看。改名不改变凭证或累计用量。停用可恢复，删除会永久撤销凭证并移出列表，保留历史流水和已冻结请求的结算依据。

白名单留空表示全部允许。模型别名仅一跳，先解析项目别名，再校验目标模型权限、确定单价，最后应用上游映射。模型目录列出所有可用、已定价的渠道模型，密钥的 `/v1/models` 仅列出授权的项目模型和别名。

## 网关调用

项目内生成的密钥使用 `Bearer rk_...`：

```sh
curl https://your-host/v1/chat/completions \
  -H "Authorization: Bearer rk_..." \
  -H "Content-Type: application/json" \
  -d '{"model":"gpt-4.1-mini","messages":[{"role":"user","content":"hello"}]}'
```

Responses 使用 `/v1/responses`；Responses WebSocket 使用同一路径升级连接，发送 `response.create` 事件。网关会保留流式响应、转发必要的请求头，并在断连时结算已观察到的用量。

### Anthropic 与 Gemini

在上游勾选 `messages` 或 `gemini`，地址使用供应商根地址或版本路径。上游拉取模型使用所选第一种协议。支持模型映射、项目别名、密钥权限、测活与实验室 JSON 调试。原生协议直通，不将 OpenAI 请求转换为其他协议。

```sh
curl "$BASE_URL/v1/messages" -H "x-api-key: $PROJECT_API_KEY" -H 'anthropic-version: 2023-06-01' -H 'Content-Type: application/json' \
  -d '{"model":"YOUR_MODEL","max_tokens":128,"messages":[{"role":"user","content":"你好"}],"stream":true}'
curl -N "$BASE_URL/v1beta/models/YOUR_MODEL:streamGenerateContent?alt=sse" -H "x-goog-api-key: $PROJECT_API_KEY" -H 'Content-Type: application/json' \
  -d '{"contents":[{"role":"user","parts":[{"text":"你好"}]}]}'
```

Gemini 非流式用 `:generateContent`，流式统一返回 SSE，支持 `/v1` 和 `/v1beta` 入口，上游使用 `/v1beta`。兼容 `?key=`，推荐使用请求头以免凭据进入代理访问日志。模型列表使用 `GET /v1/models`（Anthropic 请求头）或 `GET /v1beta/models`（Google 请求头）。

### 向量和重排

上游勾选对应协议后，可在实验室的 JSON 页签调试。请求按原生路径转发，不转换各供应商的重排格式。向量和重排可使用仅返回 prompt_tokens 或 total_tokens 的用量数据。

```sh
curl "$BASE_URL/v1/embeddings" -H "Authorization: Bearer $PROJECT_API_KEY" -H 'Content-Type: application/json' -d '{"model":"YOUR_MODEL","input":"文本"}'
curl "$BASE_URL/v1/rerank" -H "Authorization: Bearer $PROJECT_API_KEY" -H 'Content-Type: application/json' -d '{"model":"YOUR_MODEL","query":"检索词","documents":["文本一","文本二"],"top_n":1}'
```

## 安全说明

- 上游 API Key、SMTP 密码和兑换码副本使用 AES-256-GCM 加密保存。新部署自动在工作目录生成 32 字节主密钥文件 `.routir-key`，Unix 权限为 `0600`。必须单独备份，丢失或更换会导致原有密钥和兑换码无法解密。
- 用户密码使用 Argon2id；会话只保存 SHA-256 摘要，原始 token 不落库。
- 兑换码只保存摘要和加密副本，后台导出时解密；创建后仍应把导出的 CSV 当作敏感文件保管。
- `.routir-key`、数据库密码和 SMTP 凭据不要提交到版本库。

## 当前功能

- 用户注册/登录、首次管理员、停用用户、可选邮箱验证码
- 项目、渠道、上游、优先级/权重、协议列表、模型映射、业务请求头转发
- API Key 创建/停用、流式观测、请求历史、token 估算和费用
- 模型单价维护、`models.dev` 与 New API 选择性同步、未定价模型筛选
- 新库默认工具单价为 `web_search` $10 / 千次、`file_search` $2.50 / 千次、`google_search` $14 / 千次查询。参考 [OpenAI](https://developers.openai.com/api/docs/pricing) 和 [Google](https://ai.google.dev/gemini-api/docs/pricing) 公开费率，不抵扣供应商免费额度。按请求计费的 Google 模型可单独覆盖 `google_search_grounded_prompt`。已执行第 8 条迁移的库不会自动改价。
- 「计费管理 → 工具定价」按美元 / 千次设置默认价。已定价模型可按名称、前缀或正则筛选，选中后批量设置自定义价、免费或恢复继承。模型定价中移除覆盖表示继承，填 0 表示免费。Google 搜索按查询、按请求仅可启用一种正价。请求开始时保存生效单价，结算按实际工具次数乘渠道倍率。
- 批量兑换码生成、后台 CSV 导出、兑换入账
- 响应式管理控制台，桌面侧边栏和移动端抽屉导航

## 项目调试

客户端使用项目密钥作为 Bearer 凭据访问 `GET /v1/models`，返回当前渠道已启用上游中已定价的对外模型。项目内的「对话实验室」使用登录会话选择自己的已启用密钥，按协议筛选模型。支持纯文本、JSON 对象及严格 JSON Schema 结构化输出，模型和上游需支持所选格式。支持多轮图文对话、双模型对比、图片生成与编辑、非流式 JSON 调试和 cURL 导出。对比单独发起两次请求，各自计费，选中的回答进入下轮。切换任务模式会重置对话。书签仅在当前浏览器保存提示词和系统指令。

## 图像与多模态

1. 在上游勾选图片生成和图片编辑，添加对外名（例如 `image2`），映射到上游实际模型（例如 `gpt-image-2`）。展开每个模型下的协议选项可限制该模型使用的端点，不选则继承上游全部协议。
2. 在模型定价中为对外名定价。按 tokens 核算时，输出价为图片输出 tokens 的价格，图片输入价留空时沿用输入价。也可填写固定每张单价，Images 端点将只按成功返回的图片张数乘单价和渠道倍率结算。固定价不区分画幅或质量，0 表示免费。无 usage 的供应商应使用按张定价，否则只能估算文本，可能少计费用。
3. 在项目的对话实验室切换到图像模式。生成使用 `POST /v1/images/generations`，编辑使用 `POST /v1/images/edits`。编辑支持 JSON 和 multipart 文件上传，均要求传 model。HTTP 请求体上限为 32 MiB。Chat 和 Responses 支持直接传递标准图片内容块，实际识图能力取决于所选上游模型。Responses 内置生图工具按 `image_generation` 计次。

```sh
curl "$BASE_URL/v1/images/generations" -H "Authorization: Bearer $PROJECT_API_KEY" \
  -H 'Content-Type: application/json' -d '{"model":"image2","prompt":"水彩山景","size":"1024x1024"}'
curl "$BASE_URL/v1/images/edits" -H "Authorization: Bearer $PROJECT_API_KEY" \
  -F 'model=image2' -F 'image[]=@input.png' -F 'prompt=改为冬季雪景'
```

## 后续改进方向

| 优先级 | 工作 | 验收重点 |
|---|---|---|
| P0 | 预冻结精度 | 补充分模型分词器、图片用量估算，核算预估差额 |
| P0 | 异常恢复 | 对接供应商账单，核实断流、服务重启后的实际用量 |
| P1 | 成本与利润 | 按模型、渠道、项目和日期对账导出 |
| P1 | 告警 | 增加异常花费、失败率、价格缺失预警 |

## 回归测试

在 `backend` 目录执行 `cargo build` 后运行 `uv run --python 3.12 --with pgserver --with 'psycopg[binary]' --with httpx python tests/native_billing.py`。测试使用临时 PostgreSQL 和模拟上游；命令前加 `TEST_LIVE_CATALOG=1` 可额外验证公开价格同步与撤销。

在 backend 目录运行 `cargo test` 和 `cargo build`。集成测试使用本机模拟上游和独立随机 PostgreSQL schema，测试后清理。可设置 TEST_DATABASE_URL，默认从 backend/.env 读取 DATABASE_URL。测试服务占用 127.0.0.1:31991。

```sh
uv run --with 'psycopg[binary]' --with httpx python tests/gateway.py
```
