export type Row = Record<string, any>

export interface Project {
  enabled: boolean
  id: string; name: string; channel_id: string; channel: string; description: string
  monthly_used:number; monthly_budget:number|null; owner_name:string; access:string; aliases:Record<string,string>
  channel_enabled: boolean; key_count: number; requests: number; cost: number; created_at: string
}

export const agreementTitles = { terms: '服务条款', privacy: '隐私政策' } as const
export type AgreementKey = keyof typeof agreementTitles
export type Agreement = { enabled: boolean; mode: 'url' | 'markdown'; content: string }
export type Turnstile = {enabled:boolean;site_key:string;login:boolean;register:boolean;redeem:boolean}

export interface Site {
  agreements: Partial<Record<AgreementKey, Agreement>>
  turnstile: Turnstile
  agreement_version: string | null
  site_name: string; site_url: string; logo_url: string; site_description: string
  recovery_enabled:boolean; smtp_ready:boolean; registration_enabled: boolean; verification_enabled: boolean; code_minutes: number
}

export interface User {id: string; username: string; email: string; role: string; frozen:number; balance: number; unread?:number}
