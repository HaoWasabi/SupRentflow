import { API_ORIGIN } from "@/utils/api-config";
import { authenticatedFetch } from '@/utils/auth-api';
import type { ApiResponseV2 } from '../types/utility-usage-types';
import type { AiPricingParams, AiPricingResult } from '../types/ai-pricing-types';

/** Tham số bỏ trống thì backend dùng giá trị mặc định (chi phí dịch vụ bỏ trống = chưa biết). */
export type AiPricingInput = Partial<AiPricingParams>;

export async function getAiPricingForecast(
    input: AiPricingInput,
    lang: 'vi' | 'en',
): Promise<ApiResponseV2<AiPricingResult>> {
    const qs = new URLSearchParams();
    Object.entries(input).forEach(([k, v]) => {
        if (v !== undefined && Number.isFinite(v)) qs.set(k, String(v));
    });
    qs.set('lang', lang);
    const response = await authenticatedFetch(`${API_ORIGIN}/api/ai-pricing/forecast?${qs.toString()}`, {
        method: 'GET',
    });
    if (!response.ok) {
        // Backend trả `{"message": ...}` khi lỗi; đưa vào thông báo để dễ chẩn đoán.
        const body = await response.json().catch(() => null);
        const detail = body && typeof body.message === 'string' ? ` - ${body.message}` : '';
        throw new Error(`HTTP ${response.status}: Failed to load AI pricing forecast${detail}`);
    }
    return response.json();
}
