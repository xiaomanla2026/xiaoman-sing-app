/** 步骤参数 schema 的类型（只留类型；数据来自后端 /studio 的 stepSchema，即 assets/steps.json）。 */
export type StepParamType = 'number' | 'switch' | 'select' | 'text';
export type StepParamValue = string | number | boolean;

export interface StepParamOption {
  value: string;
  label: string;
}

export interface StepParamDef {
  key: string;
  label: string;
  type: StepParamType;
  default: StepParamValue;
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
  options?: StepParamOption[];
  desc?: string;
  /** true = 缺省时跟随配方/配置（例如换声步数：推荐 50、快速 25），schema default 仅作说明 */
  inherit?: boolean;
}

export interface StepSchema {
  id: string;
  name: string;
  needs: string[];
  optional: boolean;
  inputs: string[];
  outputs: string[];
  backends: string[];
  desc: string;
  group: string;
  params: StepParamDef[];
}
