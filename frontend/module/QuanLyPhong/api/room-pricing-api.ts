import { API_ORIGIN } from "@/utils/api-config";
import { authenticatedFetch } from "@/utils/auth-api";

const API_BASE_URL = `${API_ORIGIN}/api/room-pricing`;

export interface ApiResponse<T> {
  message: string;
  data: T;
}

export interface RoomPriceRecommendation {
  id: number;
  roomId: number;
  roomName: string | null;
  currentPrice: number | null;
  baseRentAtAnalysis: number | null;
  referencePrice: number | null;
  recommendedPrice: number | null;
  rangeMin: number | null;
  rangeMax: number | null;
  priceDifference: number | null;
  differencePercent: number | null;
  comparableCount: number;
  minimumComparables: number;
  holdThresholdPercent: number;
  recommendation: "INCREASE" | "HOLD" | "DECREASE" | "INSUFFICIENT_DATA";
  confidence: "LOW" | "MEDIUM" | "HIGH" | "INSUFFICIENT";
  dataScope: string;
  method: string;
  modelVersion: string;
  occupancyProbability: number | null;
  occupancyAssessment: string;
  canApply: boolean;
  insights: string[];
  generatedAt: string;
}

export interface PriceChangeResult {
  roomId: number;
  roomName: string | null;
  newBaseRent: number;
  message: string;
}

export interface PriceChangeHistory {
  id: number;
  giaCu: number | null;
  giaMoi: number | null;
  lyDo: string;
  thoiGian: string;
}

async function requestData<T>(url: string, options?: RequestInit): Promise<T> {
  const response = await authenticatedFetch(url, options);
  if (!response.ok) {
    let message = `${response.status} ${response.statusText}`;
    try {
      const body: { message?: string; data?: string } = await response.json();
      message = body.message || body.data || message;
    } catch {
      const text = await response.text().catch(() => "");
      if (text) message = text;
    }
    throw new Error(message);
  }

  const body = (await response.json()) as ApiResponse<T>;
  return body.data;
}

export const roomPricingApi = {
  analyze: (roomId: number) =>
    requestData<RoomPriceRecommendation>(
      `${API_BASE_URL}/rooms/${roomId}/analyze`,
      { method: "POST" },
    ),

  analyzeMany: (roomIds: number[]) =>
    requestData<RoomPriceRecommendation[]>(
      `${API_BASE_URL}/rooms/analyze-many`,
      {
        method: "POST",
        body: JSON.stringify({ roomIds }),
      },
    ),

  history: (roomId: number) =>
    requestData<RoomPriceRecommendation[]>(
      `${API_BASE_URL}/rooms/${roomId}/history?limit=10`,
    ),

  priceChanges: (roomId: number) =>
    requestData<PriceChangeHistory[]>(
      `${API_BASE_URL}/rooms/${roomId}/price-changes?limit=10`,
    ),

  apply: (recommendationId: number) =>
    requestData<PriceChangeResult>(
      `${API_BASE_URL}/recommendations/${recommendationId}/apply`,
      {
        method: "POST",
        body: JSON.stringify({ confirm: true }),
      },
    ),
};
