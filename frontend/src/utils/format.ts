export const money = (amount: number) => '$' + Number(amount || 0).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 10 })
export const time = (date: string) => date ? new Date(date).toLocaleString('zh-CN', {hour12: false}) : '—'
