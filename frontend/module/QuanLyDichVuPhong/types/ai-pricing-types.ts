export interface AiPricingParams {
    costElectric: number;
    costWater: number;
    fixedCostPerRoom: number;
    costGrowthPct: number;
    targetMarginPct: number;
    maxIncreasePct: number;
    gapThresholdPct: number;
    horizon: number;
    costGarbage?: number | null;
    costWifi?: number | null;
    costCable?: number | null;
    costOther?: number | null;
}

export interface AiHistoryPoint {
    month: string; // YYYY-MM
    avgRent: number | null;
    electricPrice: number | null;
    waterPrice: number | null;
    kwhPerRoom: number | null;
    m3PerRoom: number | null;
    roomsWithReadings: number | null;
    /** Tháng chưa nhập đủ chỉ số: hiển thị riêng, không dùng để dự báo */
    incomplete: boolean;
}

export interface AiForecastPoint {
    month: string;
    kwh: number;
    kwhLow: number;
    kwhHigh: number;
    m3: number;
    m3Low: number;
    m3High: number;
    revenue: number;
    cost: number;
    margin: number;
    marginPct: number;
    plannedRent: number;
    plannedMarginPct: number;
}

export interface AiStep {
    month: string;
    rent: number;
    increasePct: number;
}

export interface AiRecommendation {
    action: 'raise' | 'hold' | 'insufficient_data';
    currentRent: number;
    triggerMonth: string | null;
    milestoneMonth: string | null;
    suggestedRent: number | null;
    increasePct: number | null;
    steps: AiStep[];
    requiredRent: number | null;
    breakEvenRent: number | null;
    marketRent: number | null;
    marketGapPct: number | null;
    tenantBillIncreasePct: number | null;
    suggestedElectricPrice: number | null;
    suggestedWaterPrice: number | null;
    contractsExpiringAtMilestone: number;
    confidence: 'low' | 'medium' | 'high';
    reasons: string[];
}

export interface AiTrendEval {
    model: 'linear' | 'mean';
    mae: number;
    baselineMae: number;
    holdoutMonths: number;
}

export type AiModelKind = 'median' | 'random_forest';

export interface AiModelScore {
    model: AiModelKind;
    mae: number;
    rmse: number;
    r2: number;
}

export interface AiMarketEvaluation {
    chosen: AiModelKind;
    scores: AiModelScore[];
    trainRows: number;
    testRows: number;
    groupedSplit: boolean;
    features: string[];
    medianPrice: number;
}

export type AiRoomAction = 'consider_raise' | 'consider_lower_or_hold' | 'hold';

export interface AiRoomSuggestion {
    roomId: number;
    roomName: string | null;
    hasContract: boolean;
    currentPrice: number;
    predictedPrice: number;
    gapPct: number;
    recommendation: AiRoomAction;
    suggestedPrice: number;
}

export interface AiMarketResult {
    available: boolean;
    reason: 'not_enough_rooms' | null;
    trainingRooms: number;
    minRooms: number;
    evaluation: AiMarketEvaluation | null;
    rooms: AiRoomSuggestion[];
}

export type AiServiceKey = 'garbage' | 'wifi' | 'cable' | 'other';

export interface AiServiceSuggestion {
    key: AiServiceKey;
    currentFee: number;
    cost: number | null;
    demand: number | null;
    recommendation: 'not_priority' | 'survey_optional' | 'enter_cost' | 'review_cost' | 'keep';
}

export interface AiPricingResult {
    assumptions: AiPricingParams;
    occupiedRooms: number;
    current: { rent: number; electricPrice: number; waterPrice: number };
    history: AiHistoryPoint[];
    forecast: AiForecastPoint[];
    trend: { electric: AiTrendEval | null; water: AiTrendEval | null };
    recommendation: AiRecommendation;
    market: AiMarketResult;
    services: AiServiceSuggestion[];
    insights: string[];
    narrative: string | null;
}
