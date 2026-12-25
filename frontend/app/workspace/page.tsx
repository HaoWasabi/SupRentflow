"use client";

import MainLayout from "@/components/main-layout";
import { useAuthGuard } from "@/hook/useAuthGuard";
import WorkspaceAdmin from "@/module/QuanLyWorkspace/components/workspace-admin";

export default function WorkspacePage() {
    const { isAuthenticated, isLoading } = useAuthGuard();
    return (
        <MainLayout>
            {isLoading || !isAuthenticated ? null : <WorkspaceAdmin />}
        </MainLayout>
    );
}
