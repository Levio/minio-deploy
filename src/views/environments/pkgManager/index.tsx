import {
  Modal,
  ModalProps,
  Button,
  Form,
  Input,
  Space,
  Skeleton,
  message,
} from "antd";
import { MinusCircleOutlined, PlusOutlined } from "@ant-design/icons";
import { useConfigStore } from "@/store/configStore";

interface Props extends ModalProps {
  onClose?: () => void;
}

const PkgManager: React.FC<Props> = (props) => {
  const { loading, config, saveConfig } = useConfigStore();

  const pkgs = config?.pkgs || [];

  const onFinish = async (values: any) => {
    try {
      await saveConfig({ ...config, pkgs: values.pkgs } as any);
      message.success("保存成功");
      props.onClose?.();
    } catch (error) {
      console.error(error);
      message.error(`保存失败, ${error as string}`);
    }
  };
  return (
    <Modal open title="功能包别名管理" footer={null} onCancel={props.onClose}>
      {loading ? (
        <Skeleton active className="w-full h-200" />
      ) : (
        <Form
          name="dynamic_form_nest_item"
          onFinish={onFinish}
          style={{ maxWidth: 650 }}
          autoComplete="off"
          initialValues={{ pkgs }}
        >
          <Form.List name="pkgs">
            {(fields, { add, remove }) => (
              <>
                <div className="w-full max-h-100 overflow-auto my-4">
                  {fields.map(({ key, name, ...restField }) => (
                    <Space
                      key={key}
                      style={{ display: "flex" }}
                      align="baseline"
                    >
                      <Form.Item
                        {...restField}
                        name={[name, "name"]}
                        rules={[
                          { required: true, message: "必须填写功能包名" },
                        ]}
                      >
                        <Input
                          style={{ width: 230 }}
                          placeholder="功能包Key(等同于Minio文件夹名)"
                        />
                      </Form.Item>
                      <Form.Item
                        {...restField}
                        name={[name, "name_cn"]}
                        rules={[
                          { required: true, message: "必须填写功能包中文名" },
                        ]}
                      >
                        <Input placeholder="功能包中文名" />
                      </Form.Item>
                      <MinusCircleOutlined onClick={() => remove(name)} />
                    </Space>
                  ))}
                </div>

                <Form.Item>
                  <Button
                    type="dashed"
                    onClick={() => add()}
                    block
                    icon={<PlusOutlined />}
                  >
                    添加
                  </Button>
                </Form.Item>
              </>
            )}
          </Form.List>
          <Form.Item className="flex justify-end items-center gap-2">
            <Button className="mr-4" onClick={() => props?.onClose?.()}>
              取消
            </Button>
            <Button color="default" variant="solid" htmlType="submit">
              确认
            </Button>
          </Form.Item>
        </Form>
      )}
    </Modal>
  );
};

export default PkgManager;
