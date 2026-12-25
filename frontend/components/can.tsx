'use client';

import type { ReactNode } from 'react';
import { useCan, useCanAny } from '@/zustand/permission-store';

/**
 * Ẩn phần giao diện khi người dùng thiếu quyền. Chỉ để trải nghiệm người dùng:
 * backend luôn kiểm tra lại quyền, nên ẩn nút ở đây không thay thế kiểm tra phía server.
 */
export function Can({
    permission,
    any,
    children,
    fallback = null,
}: {
    /** Cần TẤT CẢ quyền. */
    permission?: string | string[];
    /** Cần ÍT NHẤT MỘT quyền. */
    any?: string[];
    children: ReactNode;
    fallback?: ReactNode;
}) {
    const all = permission === undefined ? [] : Array.isArray(permission) ? permission : [permission];
    const hasAll = useCan(...all);
    const hasAny = useCanAny(...(any ?? []));
    const allowed = (all.length === 0 || hasAll) && (!any || any.length === 0 || hasAny);
    return <>{allowed ? children : fallback}</>;
}
