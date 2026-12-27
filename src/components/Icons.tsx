import React from 'react';
import xiaomiLogo from '@/assets/xiaomi.svg';
import {
  Sparkles,
  Search,
  Languages,
  FileText,
  Copy,
  MessageSquare,
  Bot,
  HelpCircle,
  Settings,
  Wand2,
  Globe,
  Cpu,
  LayoutTemplate,
  Eye,
  EyeOff,
  Trash2,
  Plus,
  Check,
  RotateCw,
  ExternalLink,
  Pin,
  PinOff,
  X,
  Send,
  Square,
  ChevronDown,
  AlertCircle,
  GripVertical,
  MoreHorizontal,
  Box,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Code,
  Compass,
  BookOpen,
  Feather,
  Flame,
  Zap,
  Brain,
  PenTool,
  Share2,
  Key,
  FileCheck,
  Lightbulb,
  type LucideProps,
} from 'lucide-react';

import {
  DeepSeek,
  OpenAI,
  Claude,
  Anthropic,
  Moonshot,
  Qwen,
  Doubao,
  ByteDance,
  Perplexity,
  Phind,
  Ai360,
  Ollama,
  Gemini,
  Google,
  Grok,
  XAI,
  Zhipu,
  ChatGLM,
  Minimax,
  Baichuan,
  Stepfun,
  Mistral,
  Yi,
  SiliconCloud,
  OpenRouter,
  Groq,
  Together,
  Fireworks,
  DeepL,
  Cursor,
  Trae,
  Windsurf,
  Hunyuan,
  Tencent,
  Wenxin,
  Baidu,
  Spark,
  Cohere,
  LobeHub,
} from '@lobehub/icons';

export interface IconProps {
  name: string;
  className?: string;
  size?: number;
  mono?: boolean;
}

/**
 * Kimi 专用高对比度矢量图标（主体使用黑色 / 自适应前景色，右上角为经典 Kimi 蓝）
 */
const KimiMono: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" fillRule="evenodd" xmlns="http://www.w3.org/2000/svg" className={className}>
    <path d="M21.846 0a1.923 1.923 0 110 3.846H20.15a.226.226 0 01-.227-.226V1.923C19.923.861 20.784 0 21.846 0z" />
    <path d="M11.065 11.199l7.257-7.2c.137-.136.06-.41-.116-.41H14.3a.164.164 0 00-.117.051l-7.82 7.756c-.122.12-.302.013-.302-.179V3.82c0-.127-.083-.23-.185-.23H3.186c-.103 0-.186.103-.186.23V19.77c0 .128.083.23.186.23h2.69c.103 0 .186-.102.186-.23v-3.25c0-.069.025-.135.069-.178l2.424-2.406a.158.158 0 01.205-.023l6.484 4.772a7.677 7.677 0 003.453 1.283c.108.012.2-.095.2-.23v-3.06c0-.117-.07-.212-.164-.227a5.028 5.028 0 01-2.027-.807l-5.613-4.064c-.117-.078-.132-.279-.028-.381z" />
  </svg>
);

const KimiColor: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <path
      d="M21.846 0a1.923 1.923 0 110 3.846H20.15a.226.226 0 01-.227-.226V1.923C19.923.861 20.784 0 21.846 0z"
      fill="#1783FF"
    />
    <path
      d="M11.065 11.199l7.257-7.2c.137-.136.06-.41-.116-.41H14.3a.164.164 0 00-.117.051l-7.82 7.756c-.122.12-.302.013-.302-.179V3.82c0-.127-.083-.23-.185-.23H3.186c-.103 0-.186.103-.186.23V19.77c0 .128.083.23.186.23h2.69c.103 0 .186-.102.186-.23v-3.25c0-.069.025-.135.069-.178l2.424-2.406a.158.158 0 01.205-.023l6.484 4.772a7.677 7.677 0 003.453 1.283c.108.012.2-.095.2-.23v-3.06c0-.117-.07-.212-.164-.227a5.028 5.028 0 01-2.027-.807l-5.613-4.064c-.117-.078-.132-.279-.028-.381z"
      fill="currentColor"
    />
  </svg>
);

const Kimi: any = KimiMono;
Kimi.Color = KimiColor;

/**
 * 秘塔 AI 专用高精度矢量图标
 */
const MetasoMono: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <path
      d="M12 2L14.6 9.4L22 12L14.6 14.6L12 22L9.4 14.6L2 12L9.4 9.4L12 2Z"
      fill="currentColor"
    />
  </svg>
);

const MetasoColor: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <path
      d="M12 2L14.6 9.4L22 12L14.6 14.6L12 22L9.4 14.6L2 12L9.4 9.4L12 2Z"
      fill="url(#metaso-grad)"
    />
    <defs>
      <linearGradient id="metaso-grad" x1="2" y1="2" x2="22" y2="22" gradientUnits="userSpaceOnUse">
        <stop stopColor="#38BDF8" />
        <stop offset="0.5" stopColor="#6366F1" />
        <stop offset="1" stopColor="#A855F7" />
      </linearGradient>
    </defs>
  </svg>
);

const Metaso: any = MetasoMono;
Metaso.Color = MetasoColor;

/**
 * Felo AI 搜索专用矢量图标
 */
const FeloMono: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="2.2" />
    <ellipse cx="12" cy="12" rx="4.5" ry="9" stroke="currentColor" strokeWidth="1.8" />
    <path d="M3.5 12H20.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
  </svg>
);

const FeloColor: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <circle cx="12" cy="12" r="9" stroke="url(#felo-grad)" strokeWidth="2.2" />
    <ellipse cx="12" cy="12" rx="4.5" ry="9" stroke="url(#felo-grad)" strokeWidth="1.8" />
    <path d="M3.5 12H20.5" stroke="url(#felo-grad)" strokeWidth="1.8" strokeLinecap="round" />
    <defs>
      <linearGradient id="felo-grad" x1="3" y1="3" x2="21" y2="21" gradientUnits="userSpaceOnUse">
        <stop stopColor="#06B6D4" />
        <stop offset="1" stopColor="#3B82F6" />
      </linearGradient>
    </defs>
  </svg>
);

const Felo: any = FeloMono;
Felo.Color = FeloColor;

/**
 * Duck.ai (DuckDuckGo) 官方矢量图标
 */
const DuckAIMono: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 68 68" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <path transform="translate(-14 -14)" d="M48 18.5a29.363 29.363 0 0 1 14.319 3.704.215.215 0 0 1 .104.24c-.077.308-.19.602-.334.877-.397.761-1.376.84-2.146.46A26.882 26.882 0 0 0 48 21c-14.678 0-26.621 11.713-26.991 26.303L21 48c0 12.526 8.53 23.06 20.098 26.109-.927-2.923-3.16-10.41-5.274-19.076l-.224-.914-.002-.008c-2.712-11.078-4.927-20.126 7.214-22.968.111-.026.165-.16.092-.246-1.393-1.653-4.003-2.194-7.302-1.056-.136.047-.253-.09-.17-.206.648-.892 1.912-1.578 2.536-1.878.13-.062.122-.25-.015-.294a13.933 13.933 0 0 0-1.886-.45c-.184-.03-.201-.347-.016-.372 4.678-.629 9.563.776 12.014 3.864.024.029.057.049.093.057 8.976 1.927 9.62 16.116 8.585 16.763-.203.128-.857.055-1.719-.042-3.492-.39-10.409-1.164-4.7 9.474.056.105-.019.244-.136.262-3.164.492.917 10.63 3.935 17.283C66.085 71.53 75 60.805 75 48c0-4.203-.961-8.18-2.674-11.727-.364-.753-.294-1.703.437-2.111.306-.172.637-.304.987-.392a.11.11 0 0 1 .124.054A29.366 29.366 0 0 1 77.5 48c0 16.292-13.208 29.5-29.5 29.5S18.5 64.292 18.5 48 31.708 18.5 48 18.5Z" fill="currentColor" />
    <path transform="translate(-14 -14)" d="M65.866 18.978c.198-.79 1.32-.79 1.518 0l1.018 4.07a6.518 6.518 0 0 0 4.742 4.744l4.07 1.017c.79.198.79 1.32 0 1.518l-4.07 1.018a6.518 6.518 0 0 0-4.742 4.742l-1.018 4.07c-.198.79-1.32.79-1.518 0l-1.017-4.07a6.518 6.518 0 0 0-4.743-4.742l-4.07-1.018c-.79-.198-.79-1.32 0-1.518l4.07-1.017a6.518 6.518 0 0 0 4.743-4.743l1.017-4.07Z" fill="currentColor" />
  </svg>
);

const DuckAIColor: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className = '' }) => (
  <svg width={size} height={size} viewBox="0 0 68 68" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <path transform="translate(-14 -14)" d="M63.44 18.429c.803-3.211 5.25-3.312 6.28-.3l.09.3 1.017 4.071a4.018 4.018 0 0 0 2.923 2.923l4.071 1.018c3.315.828 3.315 5.54 0 6.369l-1.485.37A31.856 31.856 0 0 1 80 48.058c0 17.673-14.327 32-32 32-17.673 0-32-14.327-32-32 0-17.673 14.327-32 32-32a31.857 31.857 0 0 1 15.089 3.775l.351-1.403Z" fill="#F05F2B" />
    <path transform="translate(-14 -14)" fillRule="evenodd" clipRule="evenodd" d="M52.5 71.875c0-.25.061-.307-.734-1.891-2.112-4.23-4.234-10.192-3.269-14.037.176-.699-1.99-25.872-3.52-26.683-1.701-.907-3.795-2.345-5.71-2.665-.97-.155-2.245-.082-3.24.052-.177.024-.184.342-.015.4.653.221 1.447.606 1.915 1.187.088.11-.03.283-.172.288-.44.017-1.24.202-2.296 1.098-.122.104-.02.296.136.265 2.269-.449 4.585-.227 5.95 1.013.09.08.043.225-.073.257-11.847 3.22-9.502 13.525-6.348 26.172 2.914 11.683 3.983 15.235 4.276 16.198.01.036.035.062.07.077 4.026 1.665 13.03 1.68 13.03-1.106v-.625Z" fill="#DDD" />
    <path transform="translate(-14 -14)" d="M48 18.5a29.363 29.363 0 0 1 14.319 3.704.215.215 0 0 1 .104.24c-.077.308-.19.602-.334.877-.397.761-1.376.84-2.146.46A26.882 26.882 0 0 0 48 21c-14.678 0-26.621 11.713-26.991 26.303L21 48c0 12.526 8.53 23.06 20.098 26.109-.927-2.923-3.16-10.41-5.274-19.076l-.224-.914-.002-.008c-2.712-11.078-4.927-20.126 7.214-22.968.111-.026.165-.16.092-.246-1.393-1.653-4.003-2.194-7.302-1.056-.136.047-.253-.09-.17-.206.648-.892 1.912-1.578 2.536-1.878.13-.062.122-.25-.015-.294a13.933 13.933 0 0 0-1.886-.45c-.184-.03-.201-.347-.016-.372 4.678-.629 9.563.776 12.014 3.864.024.029.057.049.093.057 8.976 1.927 9.62 16.116 8.585 16.763-.203.128-.857.055-1.719-.042-3.492-.39-10.409-1.164-4.7 9.474.056.105-.019.244-.136.262-3.164.492.917 10.63 3.935 17.283C66.085 71.53 75 60.805 75 48c0-4.203-.961-8.18-2.674-11.727-.364-.753-.294-1.703.437-2.111.306-.172.637-.304.987-.392a.11.11 0 0 1 .124.054A29.366 29.366 0 0 1 77.5 48c0 16.292-13.208 29.5-29.5 29.5S18.5 64.292 18.5 48 31.708 18.5 48 18.5Z" fill="#fff" />
    <path transform="translate(-14 -14)" d="M65.866 18.978c.198-.79 1.32-.79 1.518 0l1.018 4.07a6.518 6.518 0 0 0 4.742 4.744l4.07 1.017c.79.198.79 1.32 0 1.518l-4.07 1.018a6.518 6.518 0 0 0-4.742 4.742l-1.018 4.07c-.198.79-1.32.79-1.518 0l-1.017-4.07a6.518 6.518 0 0 0-4.743-4.742l-4.07-1.018c-.79-.198-.79-1.32 0-1.518l4.07-1.017a6.518 6.518 0 0 0 4.743-4.743l1.017-4.07Z" fill="#fff" />
    <path transform="translate(-14 -14)" d="M58.141 61.349c-.683-.317-3.31 1.567-5.054 3.014-.365-.516-1.052-.89-2.602-.621-1.357.236-2.106.563-2.44 1.127-2.142-.812-5.744-2.065-6.614-.855-.952 1.323.237 7.58 1.5 8.393.66.424 3.816-1.604 5.464-3.003.266.375.694.589 1.574.569 1.33-.031 3.489-.341 3.824-.96a.684.684 0 0 0 .053-.134c1.694.633 4.675 1.303 5.34 1.203 1.736-.26-.241-8.361-1.045-8.733Z" fill="#33A055" />
    <path transform="translate(-14 -14)" d="M53.245 64.548c.072.128.13.263.179.4.241.676.635 2.824.337 3.355-.297.53-2.23.787-3.422.808-1.191.02-1.46-.416-1.701-1.091-.193-.54-.288-1.81-.286-2.538-.049-1.079.345-1.458 2.167-1.752 1.348-.219 2.06.035 2.472.47 1.914-1.43 5.108-3.445 5.419-3.077 1.553 1.837 1.75 6.21 1.413 7.97-.11.575-5.252-.57-5.252-1.19 0-2.576-.669-3.283-1.326-3.355ZM41.98 63.744c.421-.667 3.837.162 5.712.996 0 0-.385 1.746.228 3.803.18.601-4.314 3.278-4.9 2.818-.678-.533-1.925-6.216-1.04-7.617Z" fill="#39B25E" />
    <path transform="translate(-14 -14)" fillRule="evenodd" clipRule="evenodd" d="M43.634 50.203c.277-1.201 1.564-3.466 6.161-3.41 2.324-.01 5.21-.002 7.125-.22a25.624 25.624 0 0 0 6.363-1.547c1.99-.759 2.696-.59 2.943-.135.273.499-.048 1.36-.743 2.154-1.329 1.516-3.716 2.69-7.933 3.038-4.217.349-7.01-.782-8.213 1.06-.518.794-.117 2.666 3.96 3.255 5.511.795 10.037-.958 10.596.1.559 1.06-2.662 3.215-8.181 3.26-5.52.045-8.967-1.933-10.19-2.916-1.551-1.247-2.245-3.066-1.888-4.639Z" fill="#FFC95C" />
    <g transform="translate(-14 -14)" opacity="0.8" fill="#034180">
      <path d="M50.663 37.064c.308-.505.99-.894 2.108-.894 1.117 0 1.643.445 2.007.94.074.102-.039.22-.154.17l-.083-.036c-.409-.178-.91-.398-1.77-.41-.92-.013-1.5.217-1.864.416-.123.067-.317-.067-.244-.186ZM38.085 37.709c1.085-.454 1.937-.395 2.54-.253.127.03.215-.106.114-.188-.468-.377-1.515-.846-2.88-.337-1.219.455-1.793 1.398-1.797 2.019 0 .146.3.158.378.035.21-.335.56-.823 1.645-1.276Z" />
      <path fillRule="evenodd" clipRule="evenodd" d="M53.72 43.96c-.96 0-1.737-.776-1.737-1.73 0-.955.778-1.731 1.737-1.731.959 0 1.737.776 1.737 1.73 0 .955-.778 1.731-1.737 1.731Zm1.223-2.304a.45.45 0 0 0-.9 0 .45.45 0 0 0 .9 0ZM42.211 43.427a2.021 2.021 0 0 1-2.024 2.018 2.022 2.022 0 0 1-2.025-2.018c0-1.115.908-2.018 2.025-2.018 1.116 0 2.024.903 2.024 2.018Zm-.597-.67a.523.523 0 0 0-1.048 0 .523.523 0 0 0 1.048 0Z" />
    </g>
  </svg>
);

const DuckAI: any = DuckAIMono;
DuckAI.Color = DuckAIColor;

/**
 * LobeHub AI 官方矢量品牌图标映射表
 */
const Xiaomi: React.FC<{ size?: number | string; className?: string }> = ({ size = 16, className }) => (
  <img src={xiaomiLogo} width={size} height={size} className={className} alt="" aria-hidden="true" />
);

const AI_ICON_MAP: Record<string, any> = {
  Xiaomi,
  DeepSeek,
  OpenAI,
  DuckAI,
  Claude,
  Anthropic,
  Kimi,
  Moonshot,
  Qwen,
  Doubao,
  ByteDance,
  Metaso,
  Perplexity,
  Phind,
  Felo,
  Ai360,
  Ollama,
  Gemini,
  Google,
  Grok,
  XAI,
  Zhipu,
  ChatGLM,
  Minimax,
  Baichuan,
  Stepfun,
  Mistral,
  Yi,
  SiliconCloud,
  OpenRouter,
  Groq,
  Together,
  Fireworks,
  DeepL,
  Cursor,
  Trae,
  Windsurf,
  Hunyuan,
  Tencent,
  Wenxin,
  Baidu,
  Spark,
  Cohere,
  LobeHub,
};

/**
 * 显式 Lucide 通用功能图标映射表
 */
const LUCIDE_ICON_MAP: Record<string, React.ComponentType<LucideProps>> = {
  Sparkles,
  Search,
  Languages,
  FileText,
  Copy,
  MessageSquare,
  Bot,
  HelpCircle,
  Settings,
  Wand2,
  Globe,
  Cpu,
  LayoutTemplate,
  Eye,
  EyeOff,
  Trash2,
  Plus,
  Check,
  RotateCw,
  ExternalLink,
  Pin,
  PinOff,
  X,
  Send,
  Square,
  ChevronDown,
  AlertCircle,
  GripVertical,
  MoreHorizontal,
  Box,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Code,
  Compass,
  BookOpen,
  Feather,
  Flame,
  Zap,
  Brain,
  PenTool,
  Share2,
  Key,
  FileCheck,
  Lightbulb,
};

/**
 * 语义与常用简写别名映射（支持小写/中文/模型代号）
 */
const ALIAS_MAP: Record<string, string> = {
  // AI 品牌映射
  xiaomi: 'Xiaomi',
  mimo: 'Xiaomi',
  '小米': 'Xiaomi',
  deepseek: 'DeepSeek',
  'deepseek-chat': 'DeepSeek',
  'deepseek-reasoner': 'DeepSeek',
  'deepseek-r1': 'DeepSeek',
  'deepseek-v3': 'DeepSeek',
  openai: 'OpenAI',
  chatgpt: 'OpenAI',
  ChatGPT: 'OpenAI',
  'gpt-4': 'OpenAI',
  'gpt-4o': 'OpenAI',
  duckai: 'DuckAI',
  'duck.ai': 'DuckAI',
  'duck-ai': 'DuckAI',
  duckduckgo: 'DuckAI',
  ddg: 'DuckAI',
  claude: 'Claude',
  anthropic: 'Claude',
  kimi: 'Kimi',
  moonshot: 'Moonshot',
  qwen: 'Qwen',
  tongyi: 'Qwen',
  Tongyi: 'Qwen',
  '通义千问': 'Qwen',
  '通义': 'Qwen',
  '千问': 'Qwen',
  'qwen-plus': 'Qwen',
  'qwen-max': 'Qwen',
  doubao: 'Doubao',
  bytedance: 'Doubao',
  '豆包': 'Doubao',
  metaso: 'Metaso',
  'meta-so': 'Metaso',
  '秘塔': 'Metaso',
  perplexity: 'Perplexity',
  phind: 'Phind',
  felo: 'Felo',
  '360': 'Ai360',
  'ai-360': 'Ai360',
  ai360: 'Ai360',
  ollama: 'Ollama',
  gemini: 'Gemini',
  google: 'Gemini',
  grok: 'Grok',
  xai: 'Grok',
  zhipu: 'Zhipu',
  glm: 'Zhipu',
  chatglm: 'Zhipu',
  '智谱': 'Zhipu',
  '智谱清言': 'Zhipu',
  minimax: 'Minimax',
  MiniMax: 'Minimax',
  baichuan: 'Baichuan',
  '百川': 'Baichuan',
  stepfun: 'Stepfun',
  '阶跃星辰': 'Stepfun',
  mistral: 'Mistral',
  yi: 'Yi',
  siliconcloud: 'SiliconCloud',
  openrouter: 'OpenRouter',
  groq: 'Groq',
  together: 'Together',
  fireworks: 'Fireworks',
  deepl: 'DeepL',
  cursor: 'Cursor',
  trae: 'Trae',
  windsurf: 'Windsurf',
  hunyuan: 'Hunyuan',
  '腾讯混元': 'Hunyuan',
  wenxin: 'Wenxin',
  baidu: 'Wenxin',
  '文心一言': 'Wenxin',
  spark: 'Spark',
  '讯飞星火': 'Spark',
  '星火': 'Spark',

  // 通用功能别名
  Translate: 'Languages',
  Summary: 'FileText',
  Chat: 'MessageSquare',
  AiSearch: 'Search',
  Web: 'Globe',
  Model: 'Cpu',
  Prompt: 'FileText',
};

/** The primary color used by the same brand icon rendered by DynamicIcon. */
export function getIconThemeColor(name?: string): string | undefined {
  if (!name) return undefined;
  const resolvedName = ALIAS_MAP[name] || ALIAS_MAP[name.toLowerCase()] || name;
  const customColors: Record<string, string> = {
    Xiaomi: '#FF6900',
    DuckAI: '#F05F2B',
    Kimi: '#1783FF',
    Metaso: '#6366F1',
    Felo: '#3B82F6',
    Doubao: '#1E37FC',
    Gemini: '#3186FF',
  };
  const color = customColors[resolvedName] || AI_ICON_MAP[resolvedName]?.colorPrimary;
  // Monochrome logos follow the foreground so their frame remains visible in both themes.
  if (typeof color === 'string' && /^#(?:000|000000|fff|ffffff)$/i.test(color)) return 'var(--ink-2)';
  return color;
}

export interface IconItemMeta {
  name: string;
  label: string;
  /** 中文界面下的显示名；缺省时两种语言共用 `label` */
  labelZh?: string;
  keywords?: string[];
}

/**
 * 常用 AI 品牌图标元数据列表（用于图标选择器）
 */
export const POPULAR_AI_ICONS: IconItemMeta[] = [
  { name: 'Xiaomi', label: 'MiMo / Xiaomi', labelZh: 'MiMo / 小米', keywords: ['xiaomi', 'mimo', '小米'] },
  { name: 'DeepSeek', label: 'DeepSeek', labelZh: 'DeepSeek 深度求索', keywords: ['deepseek', 'r1', 'v3', '深度求索'] },
  { name: 'OpenAI', label: 'ChatGPT / OpenAI', keywords: ['openai', 'chatgpt', 'gpt', 'gpt-4o', 'o1', 'o3'] },
  { name: 'DuckAI', label: 'Duck.ai (DuckDuckGo)', labelZh: 'Duck.ai (DuckDuckGo)', keywords: ['duck', 'duckai', 'duck.ai', 'duckduckgo', 'ddg', 'privacy', '隐私'] },
  { name: 'Claude', label: 'Claude (Anthropic)', keywords: ['claude', 'anthropic', 'sonnet', 'opus', '克劳德'] },
  { name: 'Kimi', label: 'Kimi (Moonshot)', labelZh: 'Kimi (月之暗面)', keywords: ['kimi', 'moonshot', '月之暗面'] },
  { name: 'Qwen', label: 'Tongyi Qianwen (Qwen)', labelZh: '通义千问 (Qwen)', keywords: ['qwen', 'tongyi', 'aliyun', '阿里', '通义千问'] },
  { name: 'Doubao', label: 'Doubao (ByteDance)', labelZh: '豆包 (字节跳动)', keywords: ['doubao', 'bytedance', '字节', '豆包'] },
  { name: 'Metaso', label: 'Metaso AI Search', labelZh: '秘塔 AI 搜索', keywords: ['metaso', '秘塔', '搜索'] },
  { name: 'Perplexity', label: 'Perplexity Search', labelZh: 'Perplexity 搜索', keywords: ['perplexity', 'ai搜索', 'pplx'] },
  { name: 'Phind', label: 'Phind Code Search', labelZh: 'Phind 代码搜索', keywords: ['phind', 'code', '编程'] },
  { name: 'Felo', label: 'Felo Multilingual Search', labelZh: 'Felo 跨语种搜索', keywords: ['felo', '搜索', '跨语种'] },
  { name: 'Ai360', label: '360 AI Search', labelZh: '360 AI 搜索', keywords: ['360', 'ai360', '三六零'] },
  { name: 'Ollama', label: 'Ollama Local Models', labelZh: 'Ollama 本地大模型', keywords: ['ollama', 'local', '本地', 'llama'] },
  { name: 'Gemini', label: 'Google Gemini', keywords: ['gemini', 'google', '谷歌', '双子座'] },
  { name: 'Grok', label: 'xAI Grok', keywords: ['grok', 'xai', 'elon', '马斯克'] },
  { name: 'Zhipu', label: 'Zhipu ChatGLM (GLM)', labelZh: '智谱清言 (GLM)', keywords: ['zhipu', 'chatglm', 'glm', '智谱'] },
  { name: 'Minimax', label: 'MiniMax', labelZh: 'MiniMax 名之梦', keywords: ['minimax', 'abab', '名之梦'] },
  { name: 'Baichuan', label: 'Baichuan', labelZh: '百川智能', keywords: ['baichuan', '百川'] },
  { name: 'Stepfun', label: 'Stepfun (Yuewen)', labelZh: '阶跃星辰 (跃问)', keywords: ['stepfun', 'step', '跃问', '阶跃星辰'] },
  { name: 'Mistral', label: 'Mistral AI', keywords: ['mistral', 'lechat', '开源'] },
  { name: 'Yi', label: 'Yi (01.AI)', labelZh: '零一万物 (Yi)', keywords: ['yi', '01ai', '零一万物', '李开复'] },
  { name: 'SiliconCloud', label: 'SiliconFlow', labelZh: '硅基流动', keywords: ['siliconcloud', '硅基流动', 'api'] },
  { name: 'OpenRouter', label: 'OpenRouter', labelZh: 'OpenRouter 聚合', keywords: ['openrouter', '聚合'] },
  { name: 'Groq', label: 'Groq Fast Inference', labelZh: 'Groq 极速推理', keywords: ['groq', 'lpu', '极速'] },
  { name: 'DeepL', label: 'DeepL Translate', labelZh: 'DeepL 翻译', keywords: ['deepl', 'translate', '翻译'] },
  { name: 'Cursor', label: 'Cursor AI', keywords: ['cursor', 'ide', 'code'] },
  { name: 'Trae', label: 'Trae Coding Assistant', labelZh: 'Trae 编程助手', keywords: ['trae', 'byte', 'code'] },
  { name: 'Windsurf', label: 'Windsurf (Codeium)', keywords: ['windsurf', 'codeium'] },
  { name: 'Hunyuan', label: 'Hunyuan (Tencent)', labelZh: '腾讯混元', keywords: ['hunyuan', 'tencent', '腾讯', '混元'] },
  { name: 'Wenxin', label: 'Wenxin (Baidu)', labelZh: '百度文心一言', keywords: ['wenxin', 'baidu', '百度', '文心'] },
  { name: 'Spark', label: 'Spark (iFlytek)', labelZh: '讯飞星火', keywords: ['spark', 'iflytek', '讯飞', '星火'] },
  { name: 'LobeHub', label: 'LobeHub', keywords: ['lobe', 'lobehub'] },
];

/**
 * 常用通用功能 Lucide 图标列表（用于图标选择器）
 */
export const COMMON_FUNCTION_ICONS: IconItemMeta[] = [
  { name: 'Languages', label: 'Translate (Languages)', labelZh: '翻译 (Languages)', keywords: ['translate', 'languages', '翻译', '语言', '多语言'] },
  { name: 'FileText', label: 'Document/Summary (FileText)', labelZh: '文档/总结 (FileText)', keywords: ['summary', 'document', 'file', '总结', '文档', '文本'] },
  { name: 'Sparkles', label: 'AI/Polish (Sparkles)', labelZh: '智能/润色 (Sparkles)', keywords: ['sparkles', 'polish', 'ai', '润色', '智能', '闪光'] },
  { name: 'Terminal', label: 'Terminal/CLI (Terminal)', labelZh: '终端/命令行 (Terminal)', keywords: ['terminal', 'cmd', 'cli', '终端', '命令'] },
  { name: 'Code', label: 'Code/Programming (Code)', labelZh: '代码/编程 (Code)', keywords: ['code', 'program', 'developer', '代码', '编程'] },
  { name: 'Search', label: 'Search/Query (Search)', labelZh: '搜索/查询 (Search)', keywords: ['search', 'find', '搜索', '查询', '找'] },
  { name: 'Copy', label: 'Copy (Copy)', labelZh: '复制 (Copy)', keywords: ['copy', 'clipboard', '复制', '剪贴板'] },
  { name: 'MessageSquare', label: 'Chat/Q&A (MessageSquare)', labelZh: '对话/问答 (MessageSquare)', keywords: ['chat', 'message', '对话', '问答', '消息'] },
  { name: 'Brain', label: 'Deep Reasoning (Brain)', labelZh: '深度思考 (Brain)', keywords: ['brain', 'think', 'reasoning', '大脑', '思考', '推理'] },
  { name: 'Zap', label: 'Fast/Lightning (Zap)', labelZh: '极速/闪电 (Zap)', keywords: ['zap', 'fast', 'speed', '极速', '快', '闪电'] },
  { name: 'Globe', label: 'Web/Global (Globe)', labelZh: '网页/全球 (Globe)', keywords: ['web', 'globe', 'network', '网页', '全球', '浏览器'] },
  { name: 'Bot', label: 'Bot (Bot)', labelZh: '机器人 (Bot)', keywords: ['bot', 'robot', 'assistant', '机器人', '助手'] },
  { name: 'BookOpen', label: 'Reading/Knowledge (BookOpen)', labelZh: '阅读/知识 (BookOpen)', keywords: ['book', 'read', 'learn', '阅读', '知识', '书本'] },
  { name: 'Feather', label: 'Writing/Lightweight (Feather)', labelZh: '写作/轻量 (Feather)', keywords: ['feather', 'write', 'light', '写作', '羽毛', '轻量'] },
  { name: 'Flame', label: 'Inspiration/Trending (Flame)', labelZh: '灵感/热门 (Flame)', keywords: ['flame', 'hot', 'fire', '灵感', '热门', '火焰'] },
  { name: 'PenTool', label: 'Creation/Drawing (PenTool)', labelZh: '创作/绘图 (PenTool)', keywords: ['pen', 'draw', 'create', '创作', '画笔', '设计'] },
  { name: 'Lightbulb', label: 'Ideas/Creative (Lightbulb)', labelZh: '创意/点子 (Lightbulb)', keywords: ['idea', 'lightbulb', 'bulb', '点子', '创意', '灯泡'] },
  { name: 'Key', label: 'Keys/Access (Key)', labelZh: '密钥/权限 (Key)', keywords: ['key', 'auth', 'token', '密钥', '钥匙', '权限'] },
  { name: 'ShieldCheck', label: 'Security/Validation (ShieldCheck)', labelZh: '安全/校验 (ShieldCheck)', keywords: ['shield', 'safe', 'security', '安全', '盾牌', '校验'] },
  { name: 'Wand2', label: 'Magic/Transform (Wand2)', labelZh: '魔法/转换 (Wand2)', keywords: ['magic', 'wand', 'convert', '魔法', '转换', '魔棒'] },
  { name: 'Share2', label: 'Share/Collaborate (Share2)', labelZh: '分享/协作 (Share2)', keywords: ['share', 'network', '分享', '协作'] },
];

/**
 * 智能动态图标组件：
 * 1. 优先匹配 LobeHub AI 品牌矢量图标，默认展示官方原生色彩 (.Color)，提供高辨识度；
 * 2. 匹配 Lucide 通用矢量图标；
 * 3. 缺省回退至 Sparkles。
 */
export const DynamicIcon: React.FC<IconProps> = ({
  name,
  className = '',
  size = 16,
  mono = false,
}) => {
  if (!name) {
    return <Sparkles size={size} className={className} />;
  }

  // 1. 归一化解析别名
  const resolvedName = ALIAS_MAP[name] || ALIAS_MAP[name.toLowerCase()] || name;

  // 2. 尝试匹配 LobeHub AI 品牌图标
  const AiComponent = AI_ICON_MAP[resolvedName] || AI_ICON_MAP[name];
  if (AiComponent) {
    if (!mono && AiComponent.Color) {
      const ColorComponent = AiComponent.Color;
      return <ColorComponent size={size} className={className} />;
    }
    return <AiComponent size={size} className={className} />;
  }

  // 3. 尝试匹配 Lucide 通用图标
  const LucideComponent =
    LUCIDE_ICON_MAP[resolvedName] || LUCIDE_ICON_MAP[name] || Sparkles;

  return <LucideComponent size={size} className={className} />;
};
