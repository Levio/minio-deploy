import React, { useEffect, useState } from "react";
import { Checkbox, Empty, Modal, Tag } from "antd";
import type { ImportPreview } from "../../types/config";

interface ImportEnvironmentModalProps {
  open: boolean;
  preview: ImportPreview | null;
  /** 用户选择的文件名，仅用于弹窗标题展示 */
  fileName?: string;
  confirming: boolean;
  onCancel: () => void;
  /** 回传用户勾选覆盖的冲突项（值为现有环境 id），未勾选即不覆盖 */
  onConfirm: (overwriteConflictKeys: string[]) => void;
}

/**
 * 导入预览 + 冲突覆盖确认弹窗。
 *
 * - 冲突项一律默认不勾选（默认不覆盖），用户可逐条勾选；
 * - 勾选后确认导入会覆盖对应现有环境（保留现有环境 id）；
 * - 校验失败的项只展示原因，不会导入。
 */
const ImportEnvironmentModal: React.FC<ImportEnvironmentModalProps> = ({
  open,
  preview,
  fileName,
  confirming,
  onCancel,
  onConfirm,
}) => {
  const [overwriteKeys, setOverwriteKeys] = useState<string[]>([]);

  // 每次打开或预览内容变化时清空勾选，确保默认不覆盖
  useEffect(() => {
    if (open) {
      setOverwriteKeys([]);
    }
  }, [open, preview]);

  const addableCount = preview?.environments.length ?? 0;
  const conflictCount = preview?.conflicts.length ?? 0;
  const invalidCount = preview?.invalid.length ?? 0;
  // 已勾选覆盖的冲突条数（默认 0：默认不覆盖）
  const selectedConflictCount = (preview?.conflicts ?? []).filter((conflict) =>
    overwriteKeys.includes(conflict.existing.id)
  ).length;
  const allConflictsSelected =
    conflictCount > 0 && selectedConflictCount === conflictCount;
  // 没有可新增项、也没有勾选任何覆盖项时，导入不会产生任何变更
  const nothingToImport = addableCount === 0 && overwriteKeys.length === 0;

  const toggleAllConflicts = (checked: boolean) => {
    setOverwriteKeys(
      checked
        ? Array.from(
            new Set((preview?.conflicts ?? []).map((c) => c.existing.id))
          )
        : []
    );
  };

  const toggleOverwrite = (existingId: string, checked: boolean) => {
    setOverwriteKeys((prev) =>
      checked
        ? prev.includes(existingId)
          ? prev
          : [...prev, existingId]
        : prev.filter((id) => id !== existingId)
    );
  };

  return (
    <Modal
      open={open}
      title={fileName ? `导入环境 - ${fileName}` : "导入环境"}
      width={680}
      okText="确认导入"
      cancelText="取消"
      confirmLoading={confirming}
      okButtonProps={{ disabled: !preview || nothingToImport }}
      onOk={() => onConfirm(overwriteKeys)}
      onCancel={onCancel}
      destroyOnHidden
    >
      {!preview ? (
        <Empty description="尚未解析到可导入的配置" />
      ) : (
        <div className="flex flex-col gap-4 max-h-[60vh] overflow-auto">
          <div className="flex items-center gap-2">
            <Tag color="green">可新增 {addableCount}</Tag>
            <Tag color="orange">冲突 {conflictCount}</Tag>
            <Tag color="red">校验失败 {invalidCount}</Tag>
          </div>

          {conflictCount > 0 && (
            <div className="flex flex-col gap-2">
              <div className="font-bold">
                冲突环境（{conflictCount}）
              </div>
              <div className="text-gray-500 text-xs">
                以下导入环境与现有环境的主机+端口完全相同，默认不覆盖；
                勾选「覆盖现有环境」后，确认导入会用导入项覆盖对应现有环境（保留现有环境 id）。
              </div>
              <Checkbox
                checked={allConflictsSelected}
                indeterminate={
                  selectedConflictCount > 0 && !allConflictsSelected
                }
                onChange={(e) => toggleAllConflicts(e.target.checked)}
              >
                全选冲突项（已勾选覆盖 {selectedConflictCount} / {conflictCount}）
              </Checkbox>
              <div className="flex flex-col gap-1">
                {preview.conflicts.map((conflict, index) => {
                  const existingId = conflict.existing.id;
                  return (
                    <Checkbox
                      key={`${existingId}-${conflict.imported.id}-${index}`}
                      checked={overwriteKeys.includes(existingId)}
                      onChange={(e) =>
                        toggleOverwrite(existingId, e.target.checked)
                      }
                    >
                      <span>
                        覆盖现有环境「{conflict.existing.name}」
                        <span className="text-gray-400">
                          （{conflict.existing.minio.host}:
                          {conflict.existing.minio.port}）
                        </span>
                        ，导入项「{conflict.imported.name}」
                        <span className="text-gray-400">
                          （{conflict.imported.minio.host}:
                          {conflict.imported.minio.port}）
                        </span>
                      </span>
                    </Checkbox>
                  );
                })}
              </div>
            </div>
          )}

          {addableCount > 0 && (
            <div className="flex flex-col gap-2">
              <div className="font-bold">将新增的环境（{addableCount}）</div>
              <div className="flex flex-col gap-1">
                {preview.environments.map((environment) => (
                  <div key={environment.id} className="text-sm">
                    <Tag color="green">新增</Tag>
                    {environment.name}
                    <span className="text-gray-400 ml-2">
                      {environment.minio.host}:{environment.minio.port}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {invalidCount > 0 && (
            <div className="flex flex-col gap-2">
              <div className="font-bold">校验失败的环境（{invalidCount}）</div>
              <div className="text-gray-500 text-xs">
                以下环境未通过校验，确认导入时会跳过，不会写入配置。
              </div>
              <div className="flex flex-col gap-1">
                {preview.invalid.map((invalid) => (
                  <div
                    key={`${invalid.index}-${invalid.name}`}
                    className="text-sm text-red-500"
                  >
                    <Tag color="red">不导入</Tag>
                    {invalid.name || "（未命名环境）"}
                    <span className="text-gray-400 ml-2">
                      {invalid.host}:{invalid.port}
                    </span>
                    ：{invalid.reason}
                  </div>
                ))}
              </div>
            </div>
          )}

          {addableCount === 0 && conflictCount === 0 && invalidCount > 0 && (
            <div className="text-gray-500 text-xs">
              没有可导入的环境，请检查文件内容后重试。
            </div>
          )}
        </div>
      )}
    </Modal>
  );
};

export default ImportEnvironmentModal;
