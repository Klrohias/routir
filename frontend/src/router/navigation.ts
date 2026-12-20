import {
  Activity,
  Archive, Bell, BookOpen, Gauge, History, Scale, SlidersHorizontal, Coins, ReceiptText,
  ChartNoAxesCombined,
  FolderKanban,
  KeyRound,
  LayoutGrid,
  Library,
  MessagesSquare,
  Network,
  RefreshCw,
  ScrollText,
  Server,
  Settings,
  Tags,
  Ticket,
  UserRound,
  Users,
  Wallet,
} from 'lucide-vue-next'

export const pages = {
  dashboard: ['运营仪表盘', Gauge],
  requests: ['全站请求', Activity],
  controls: ['网关策略与告警', SlidersHorizontal],
  costs: ['采购成本', Coins],
  funds: ['全站资金流水', BookOpen],
  reconcile: ['资金对账', Scale],
  audit: ['操作审计', History],
  archive: ['资源归档', Archive],
  wallet: ['资金明细', ReceiptText],
  notices: ['通知中心', Bell],
  projects: ['项目列表', FolderKanban],
  catalog: ['模型目录', Library],
  ledger: ['费用流水', ScrollText],
  billing: ['余额与充值', Wallet],
  profile: ['个人设置', UserRound],
  overview: ['项目概览', LayoutGrid],
  studio: ['对话实验室', MessagesSquare],
  keys: ['API 密钥', KeyRound],
  live: ['实时观测', Activity],
  usage: ['用量统计', ChartNoAxesCombined],
  team: ['设置', Settings],
  statement: ['分账与月账单', ReceiptText],
  channels: ['渠道管理', Network],
  upstreams: ['上游管理', Server],
  monitor: ['模型监控', Activity],
  prices: ['模型定价', Tags],
  tools: ['工具定价', SlidersHorizontal],
  sync: ['定价同步', RefreshCw],
  codes: ['兑换码', Ticket],
  users: ['用户管理', Users],
  settings: ['系统设置', Settings],
} as const

export type Page = keyof typeof pages

export const workspace: Page[] = ['projects', 'catalog']
export const account: Page[] = ['ledger', 'wallet', 'billing', 'notices', 'profile']
export const projectMenu: Page[] = ['overview', 'studio', 'keys', 'live', 'usage', 'ledger', 'statement', 'team']
export const adminGroups:Record<string,Page[]> = {
  平台运营: ['dashboard','requests','users','audit'],
  网关管理: ['channels','upstreams','monitor','controls','archive'],
  计费管理: ['prices','tools','sync','costs','funds','reconcile','codes'],
  系统管理: ['settings'],
}
export const platform = Object.values(adminGroups).flat()
